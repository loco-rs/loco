# The loco-orm guide

Start with [basics](basics.md), then [querying](querying.md). Every page is a doctest (`cargo test -p loco-orm --features guide --doc`).
Sections of the topic pages keep the numbers they were first written under; the SPEC and the decision log cite them as `§N`, and the table below finds the page.

## Where a new section goes

Pick the page by topic (the table above), never `querying.md` by default: reading and expressions go to `querying.md`; association declarations and loading to `associations-loading.md`; creating, updating and deleting to `writes.md`; callbacks and validations to `callbacks-and-validations.md`; STI, keys, enums, numeric and serialized types to `models-and-types.md`; PostgreSQL-only types and operators to `pg-types.md`; connections, pools, schema, dump, tasks and the SQL log to `connections-and-schema.md`; encryption to `encryption.md`; cross-context workloads to `differential-tests.md`. Number the section with the next free number: the highest `§N` in the table below, plus one (check `index.md` right before you push; if two units pick the same number the later merge renumbers its own). Append it at the end of the page, as `## N. Title (UNIT, Dnnn)`, and add its row to this table.

## Pages

| Page | What it covers |
|---|---|
| [basics](basics.md) | The model, the connection, the first queries; read first. |
| [querying](querying.md) | Reading: finders, conditions, ordering, grouping, joins, scopes, calculations, windows, expressions, batches, the query cache. |
| [associations](associations.md) | Declaring associations and the everyday reads and writes. |
| [associations-loading](associations-loading.md) | Through, polymorphic and scoped associations, preloading, strict loading, collections. |
| [writes](writes.md) | Creating, updating and deleting rows: single and bulk writes, counters, touch, dirty tracking, nested attributes, autosave, soft delete. |
| [callbacks-and-validations](callbacks-and-validations.md) | Callback chains, commit and rollback callbacks, validations and their contexts. |
| [models-and-types](models-and-types.md) | Single-table inheritance, composite keys, enums, serialized values, numeric types, signed ids. |
| [pg-types](pg-types.md) | PostgreSQL value types and operators: ranges, hstore, geometric, network, arrays, JSON, full-text, money. |
| [connections-and-schema](connections-and-schema.md) | Connections, pools and roles, schema reflection and dump, database tasks, isolation, the SQL log. |
| [migrations](migrations.md) | Migrations and the schema DSL. |
| [fixtures](fixtures.md) | Fixtures for tests. |
| [encryption](encryption.md) | Encrypted attributes, key providers, contexts. |
| [differential-tests](differential-tests.md) | Workloads run through several contexts and compared; what is tested. |

## Numbered sections

| § | Section | Page |
|---|---|---|
| 1 | [Key providers](encryption.md#1-key-providers) | encryption |
| 1 | [What the query interface is](querying.md#1-what-the-query-interface-is) | querying |
| 2 | [Contexts](encryption.md#2-contexts) | encryption |
| 2 | [Retrieving records](querying.md#2-retrieving-records) | querying |
| 3 | [MessagePack](encryption.md#3-messagepack) | encryption |
| 3 | [Conditions](querying.md#3-conditions) | querying |
| 4 | [Uniqueness and `DOWNCASE`](encryption.md#4-uniqueness-and-downcase) | encryption |
| 4 | [Ordering](querying.md#4-ordering) | querying |
| 5 | [Fixtures](encryption.md#5-fixtures) | encryption |
| 5 | [Selecting specific fields](querying.md#5-selecting-specific-fields) | querying |
| 6 | [Lower-level pieces](encryption.md#6-lower-level-pieces) | encryption |
| 6 | [Limit and offset](querying.md#6-limit-and-offset) | querying |
| 7 | [Not covered](encryption.md#7-not-covered) | encryption |
| 7 | [Grouping](querying.md#7-grouping) | querying |
| 8 | [Having](querying.md#8-having) | querying |
| 9 | [Overriding conditions](querying.md#9-overriding-conditions) | querying |
| 10 | [Null relation](querying.md#10-null-relation) | querying |
| 11 | [Read-only records](querying.md#11-read-only-records) | querying |
| 12 | [Locking records for update](querying.md#12-locking-records-for-update) | querying |
| 13 | [Joining tables](querying.md#13-joining-tables) | querying |
| 14 | [Eager loading](associations-loading.md#14-eager-loading) | associations-loading |
| 15 | [Scopes](querying.md#15-scopes) | querying |
| 16 | [Dynamic finders](querying.md#16-dynamic-finders) | querying |
| 17 | [Enums](models-and-types.md#17-enums) | models-and-types |
| 18 | [Method chaining](querying.md#18-method-chaining) | querying |
| 19 | [Find or create](writes.md#19-find-or-create) | writes |
| 20 | [Finding by SQL](querying.md#20-finding-by-sql) | querying |
| 21 | [Existence of records](querying.md#21-existence-of-records) | querying |
| 22 | [Calculations](querying.md#22-calculations) | querying |
| 23 | [Running EXPLAIN](querying.md#23-running-explain) | querying |
| 24 | [Set operations and common table expressions](querying.md#24-set-operations-and-common-table-expressions) | querying |
| 25 | [CASE and concatenation](querying.md#25-case-and-concatenation) | querying |
| 26 | [Bitwise operators](querying.md#26-bitwise-operators) | querying |
| 27 | [Keys as integers](models-and-types.md#27-keys-as-integers) | models-and-types |
| 28 | [Inserting without reading back](writes.md#28-inserting-without-reading-back) | writes |
| 29 | [Updating and deleting a limited set](querying.md#29-updating-and-deleting-a-limited-set) | querying |
| 30 | [Array columns (PostgreSQL)](pg-types.md#30-array-columns-postgresql) | pg-types |
| 31 | [Table aliases and self-joins](querying.md#31-table-aliases-and-self-joins) | querying |
| 32 | [A select as one value, and a select with no table](querying.md#32-a-select-as-one-value-and-a-select-with-no-table) | querying |
| 33 | [Comparing an integer with a double](querying.md#33-comparing-an-integer-with-a-double) | querying |
| 34 | [Insert from a select](writes.md#34-insert-from-a-select) | writes |
| 35 | [JSON containment (PostgreSQL)](pg-types.md#35-json-containment-postgresql) | pg-types |
| 36 | [Distinct aggregates](querying.md#36-distinct-aggregates) | querying |
| 37 | [Exact averages](querying.md#37-exact-averages) | querying |
| 38 | [The nth row](querying.md#38-the-nth-row) | querying |
| 39 | [Is there a row past the offset?](querying.md#39-is-there-a-row-past-the-offset) | querying |
| 40 | [Through, nested joins, grouping over a join](associations-loading.md#40-through-nested-joins-grouping-over-a-join) | associations-loading |
| 41 | [Checking a record before it is written](querying.md#41-checking-a-record-before-it-is-written) | querying |
| 42 | [A has_one through a polymorphic join](associations-loading.md#42-a-hasone-through-a-polymorphic-join) | associations-loading |
| 43 | [Association scopes, many-to-many, dependent through, nested through](associations-loading.md#43-association-scopes-many-to-many-dependent-through-nested-through) | associations-loading |
| 44 | [Dependents and counter caches across a relation](associations-loading.md#44-dependents-and-counter-caches-across-a-relation) | associations-loading |
| 45 | [Unique values and validation contexts](callbacks-and-validations.md#45-unique-values-and-validation-contexts) | callbacks-and-validations |
| 46 | [Preloading through a has_one, and a missing owner](associations-loading.md#46-preloading-through-a-hasone-and-a-missing-owner) | associations-loading |
| 47 | [Stamps, quiet writes, returned keys and schema tables](connections-and-schema.md#47-stamps-quiet-writes-returned-keys-and-schema-tables) | connections-and-schema |
| 48 | [Reading the other side without a query: inverse_of](associations-loading.md#48-reading-the-other-side-without-a-query-inverseof) | associations-loading |
| 49 | [Association writers](associations-loading.md#49-association-writers) | associations-loading |
| 50 | [Default scope, `unscoped` and `unscope`](querying.md#50-default-scope-unscoped-and-unscope) | querying |
| 51 | [Autosave: saving a record with what it owns](writes.md#51-autosave-saving-a-record-with-what-it-owns) | writes |
| 52 | [Collection operations: reading, batching, a loaded collection](associations-loading.md#52-collection-operations-reading-batching-a-loaded-collection) | associations-loading |
| 53 | [Single-table inheritance](models-and-types.md#53-single-table-inheritance) | models-and-types |
| 54 | [Merging queries](querying.md#54-merging-queries) | querying |
| 55 | [The query cache](querying.md#55-the-query-cache) | querying |
| 56 | [Looking at the schema: `db.schema()`](connections-and-schema.md#56-looking-at-the-schema-dbschema) | connections-and-schema |
| 57 | [Association scopes: limits, joins and the owner](associations-loading.md#57-association-scopes-limits-joins-and-the-owner) | associations-loading |
| 58 | [Singular writers: reload, build and habtm assignment](associations-loading.md#58-singular-writers-reload-build-and-habtm-assignment) | associations-loading |
| 59 | [Dirty tracking and `create_with`](writes.md#59-dirty-tracking-and-createwith) | writes |
| 60 | [Nested attributes: saving what a form sends](writes.md#60-nested-attributes-saving-what-a-form-sends) | writes |
| 61 | [Single-table inheritance, second pass: associations, `widen`, bulk writes](associations-loading.md#61-single-table-inheritance-second-pass-associations-widen-bulk-writes) | associations-loading |
| 62 | [Callback chains](callbacks-and-validations.md#62-callback-chains) | callbacks-and-validations |
| 63 | [Collection writes and many-to-many](associations-loading.md#63-collection-writes-and-many-to-many) | associations-loading |
| 64 | [Schema dump and database tasks](connections-and-schema.md#64-schema-dump-and-database-tasks) | connections-and-schema |
| 65 | [Batches as relations, and queries that load in the background](querying.md#65-batches-as-relations-and-queries-that-load-in-the-background) | querying |
| 66 | [Deprecated associations, scoping blocks and events](associations-loading.md#66-deprecated-associations-scoping-blocks-and-events) | associations-loading |
| 67 | [Bulk writes on the pool, records as rows, one upsert `set`](connections-and-schema.md#67-bulk-writes-on-the-pool-records-as-rows-one-upsert-set) | connections-and-schema |
| 68 | [`composed_of`, `implicit_order_column` and `alias_attribute`](models-and-types.md#68-composedof-implicitordercolumn-and-aliasattribute) | models-and-types |
| 69 | [Forcing, clearing and locking a changed column](writes.md#69-forcing-clearing-and-locking-a-changed-column) | writes |
| 70 | [Autosave graphs: collections, stored children, unsaved parents (A5, D164)](associations-loading.md#70-autosave-graphs-collections-stored-children-unsaved-parents-a5-d164) | associations-loading |
| 71 | [Counter updates: `update_counters`, `increment_counter`, `reset_counters`](writes.md#71-counter-updates-updatecounters-incrementcounter-resetcounters) | writes |
| 72 | [`annotate` and `create_all`](writes.md#72-annotate-and-createmany) | writes |
| 73 | [Finding several rows by key: `find_many` (Q4, D169)](querying.md#73-finding-several-rows-by-key-findmany-q4-d169) | querying |
| 74 | [`belongs_to` with `dependent`, and preloads over many keys (E3, D170)](associations-loading.md#74-belongsto-with-dependent-and-preloads-over-many-keys-e3-d170) | associations-loading |
| 75 | [Relation state: `size`, `many`, `load` (R2, D171)](querying.md#75-relation-state-size-many-load-r2-d171) | querying |
| 76 | [Finder and calculation recipes (Q5, D172)](querying.md#76-finder-and-calculation-recipes-q5-d172) | querying |
| 77 | [Composing relations: `or`, `merge`, `unscope`, `abs` (R3, D173)](querying.md#77-composing-relations-or-merge-unscope-abs-r3-d173) | querying |
| 78 | [`eager_load`: one JOINed statement (E4, D174)](associations-loading.md#78-eagerload-one-joined-statement-e4-d174) | associations-loading |
| 79 | [`to_sql`, grouped and joined `update_all`, row values (R4, D175)](writes.md#79-tosql-grouped-and-joined-updateall-row-values-r4-d175) | writes |
| 80 | [`destroy` on a has_many collection (H4, D176)](associations-loading.md#80-destroy-on-a-hasmany-collection-h4-d176) | associations-loading |
| 81 | [Persistence recipes (P3, D177)](writes.md#81-persistence-recipes-p3-d177) | writes |
| 82 | [Through collections: the key a join row stores, and a scope over a default scope (T4, D179)](associations-loading.md#82-through-collections-the-key-a-join-row-stores-and-a-scope-over-a-default-scope-t4-d179) | associations-loading |
| 83 | [Finder recipes: self-joins, raw finders, membership (Q6, D180)](querying.md#83-finder-recipes-self-joins-raw-finders-membership-q6-d180) | querying |
| 84 | [`relations_test` remainder (R5, D181)](querying.md#84-relationstest-remainder-r5-d181) | querying |
| 85 | [Counting and listing over an eager load (C3, D183)](associations-loading.md#85-counting-and-listing-over-an-eager-load-c3-d183) | associations-loading |
| 86 | [A delete with dependents is all or nothing (B2, D184)](associations-loading.md#86-a-delete-with-dependents-is-all-or-nothing-b2-d184) | associations-loading |
| 87 | [Preloading rows you already hold (A6, D185)](associations-loading.md#87-preloading-rows-you-already-hold-a6-d185) | associations-loading |
| 88 | [Bulk writes through a relation, `record_timestamps`, and shared parents (I3, D186)](associations-loading.md#88-bulk-writes-through-a-relation-recordtimestamps-and-shared-parents-i3-d186) | associations-loading |
| 89 | [Composite primary keys (CK, D187)](models-and-types.md#89-composite-primary-keys-ck-d187) | models-and-types |
| 90 | [Dependent cascades that come back, and batches with a bound (G2, D188)](associations-loading.md#90-dependent-cascades-that-come-back-and-batches-with-a-bound-g2-d188) | associations-loading |
| 91 | [An explicit lock version, `touch` on a polymorphic reference, stamps before hooks (LT, D189)](associations-loading.md#91-an-explicit-lock-version-touch-on-a-polymorphic-reference-stamps-before-hooks-lt-d189) | associations-loading |
| 92 | [A table the chain reads twice (PK, D190)](querying.md#92-a-table-the-chain-reads-twice-pk-d190) | querying |
| 93 | [Integer-backed enums (EN, D191)](models-and-types.md#93-integer-backed-enums-en-d191) | models-and-types |
| 94 | [Commit and rollback callbacks that fail, `BEGIN IMMEDIATE` (TX, D192)](callbacks-and-validations.md#94-commit-and-rollback-callbacks-that-fail-begin-immediate-tx-d192) | callbacks-and-validations |
| 95 | [`unscope` of annotations and grouping, `HAVING` on a plain query (SC, D193)](querying.md#95-unscope-of-annotations-and-grouping-having-on-a-plain-query-sc-d193) | querying |
| 96 | [A through writer reads its link with the link's scope (NA, D194)](associations-loading.md#96-a-through-writer-reads-its-link-with-the-links-scope-na-d194) | associations-loading |
| 97 | [Scoped relations under an alias, and a relation joined twice (IJ, D195)](querying.md#97-scoped-relations-under-an-alias-and-a-relation-joined-twice-ij-d195) | querying |
| 98 | [`excluding`, `in_order_of`, and a composite-key bulk delete (RQ, D196)](writes.md#98-excluding-inorderof-and-a-composite-key-bulk-delete-rq-d196) | writes |
| 99 | [Counters on a polymorphic reference, merged `from` and aliased joins (CD, D197)](associations-loading.md#99-counters-on-a-polymorphic-reference-merged-from-and-aliased-joins-cd-d197) | associations-loading |
| 100 | [A model, then the columns the statement added (FC, D198)](querying.md#100-a-model-then-the-columns-the-statement-added-fc-d198) | querying |
| 101 | [`new`, `build` and `first_or_initialize` on a relation, `find_or_create_by` that survives a race (RT, D199)](writes.md#101-new-build-and-firstorinitialize-on-a-relation-findorcreateby-that-survives-a-race-rt-d199) | writes |
| 102 | [Deleting join rows moves the join's counter, `numericality` (AB, D200)](callbacks-and-validations.md#102-deleting-join-rows-moves-the-joins-counter-numericality-ab-d200) | callbacks-and-validations |
| 103 | [A draft that reads back, and a hook that writes](writes.md#103-a-draft-that-reads-back-and-a-hook-that-writes) | writes |
| 104 | [A relation scope that removes the default scope (HM, D201)](associations-loading.md#104-a-relation-scope-that-removes-the-default-scope-hm-d201) | associations-loading |
| 105 | [A through that keeps a count, writes a polymorphic source, and unscopes (HT, D202)](associations-loading.md#105-a-through-that-keeps-a-count-writes-a-polymorphic-source-and-unscopes-ht-d202) | associations-loading |
| 106 | [A scope that reorders (EG, D203)](querying.md#106-a-scope-that-reorders-eg-d203) | querying |
| 107 | [Preloading rows you already hold, and what a preloader here does not do (AS, D204)](associations-loading.md#107-preloading-rows-you-already-hold-and-what-a-preloader-here-does-not-do-as-d204) | associations-loading |
| 108 | [Relations over a composite key (CR, D206)](models-and-types.md#108-relations-over-a-composite-key-cr-d206) | models-and-types |
| 109 | [A preloader over rows you hold, and an optional polymorphic reference (PL, D207)](associations-loading.md#109-a-preloader-over-rows-you-hold-and-an-optional-polymorphic-reference-pl-d207) | associations-loading |
| 110 | [`through` in a graph, where an autosave runs, association callbacks (AU, D209)](callbacks-and-validations.md#110-through-in-a-graph-where-an-autosave-runs-association-callbacks-au-d209) | callbacks-and-validations |
| 114 | [A table read twice by `eager_load`, and joins inside relation scopes (JS, D214)](associations-loading.md#114-a-table-read-twice-by-eagerload-and-joins-inside-relation-scopes-js-d214) | associations-loading |
| 115 | [Soft delete (SO, D215)](writes.md#115-soft-delete-so-d215) | writes |
| 116 | [Transaction options, timeouts, lazy transactions (TO, D216)](connections-and-schema.md#116-transaction-options-timeouts-lazy-transactions-to-d216) | connections-and-schema |
| 117 | [Default scopes, `create_with`, `rewhere`, `unscope` and `extending` (DS, D217)](querying.md#117-default-scopes-createwith-rewhere-unscope-and-extending-ds-d217) | querying |
| 118 | [Reflection is a value, and an extension is a trait (HB, D218)](connections-and-schema.md#118-reflection-is-a-value-and-an-extension-is-a-trait-hb-d218) | connections-and-schema |
| 119 | [Rows that cannot be written, values that tidy themselves, tokens, and touches that wait (RR, D219)](writes.md#119-rows-that-cannot-be-written-values-that-tidy-themselves-tokens-and-touches-that-wait-rr-d219) | writes |
| 120 | [What loco-orm refuses that Rails refuses (SA, D220)](callbacks-and-validations.md#120-what-loco-orm-refuses-that-rails-refuses-sa-d220) | callbacks-and-validations |
| 121 | [Model-level validation, `valid()` and `validates_associated` (VA, D221)](callbacks-and-validations.md#121-model-level-validation-valid-and-validatesassociated-va-d221) | callbacks-and-validations |
| 122 | [Nested habtm, `set_ids` in the update, polymorphic columns, aggregates (HC, D223)](associations-loading.md#122-nested-habtm-setids-in-the-update-polymorphic-columns-aggregates-hc-d223) | associations-loading |
| 125 | [Conditional DDL, constraints, comments, bulk alters and table names in migrations (MG, D229)](connections-and-schema.md#125-conditional-ddl-constraints-comments-bulk-alters-and-table-names-in-migrations-mg-d229) | connections-and-schema |
| 126 | [Query logs, annotate, the statement cache and index-aware uniqueness (QL, D230)](connections-and-schema.md#126-query-logs-annotate-the-statement-cache-and-index-aware-uniqueness-ql-d230) | connections-and-schema |
| 127 | [`disable_joins`: a `through` read one statement per link (DJ, D231)](associations-loading.md#127-disablejoins-a-through-read-one-statement-per-link-dj-d231) | associations-loading |
| 128 | [Delegated types, typed events, and what Rails reads from strings (DT, D235)](models-and-types.md#128-delegated-types-typed-events-and-what-rails-reads-from-strings-dt-d235) | models-and-types |
| 129 | [Batches ordered per column, `explain`, a join inside `from_query` (BX, D236)](querying.md#129-batches-ordered-per-column-explain-a-join-inside-fromquery-bx-d236) | querying |
| 130 | [Index and enum renames, timestamp checks, extensions, virtual tables and more migration DDL (M2, D239)](connections-and-schema.md#130-index-and-enum-renames-timestamp-checks-extensions-virtual-tables-and-more-migration-ddl-m2-d239) | connections-and-schema |
| 131 | [Dirty-tracking remainders, raw connections, optimizer hints and `LIKE` escapes (DY, D240)](connections-and-schema.md#131-dirty-tracking-remainders-raw-connections-optimizer-hints-and-like-escapes-dy-d240) | connections-and-schema |
| 132 | [Signed ids and `generates_token_for` (SG, D241)](models-and-types.md#132-signed-ids-and-generatestokenfor-sg-d241) | models-and-types |
| 133 | [Composite keys end to end: key order and `through` writers (CK, D243)](associations-loading.md#133-composite-keys-end-to-end-key-order-and-through-writers-ck-d243) | associations-loading |
| 134 | [Default loads and default joins (SC, D246)](querying.md#134-default-loads-and-default-joins-sc-d246) | querying |
| 135 | [Partial records, a common table or a select read as the model's table, loaded `pluck` (MS, D247)](associations-loading.md#135-partial-records-a-common-table-or-a-select-read-as-the-models-table-loaded-pluck-ms-d247) | associations-loading |
| 136 | [Eager loading and preload statement shape (EP, D248)](associations-loading.md#136-eager-loading-and-preload-statement-shape-ep-d248) | associations-loading |
| 137 | [Decimal transients, `find` messages, validating children in a context (VI, D249)](callbacks-and-validations.md#137-decimal-transients-find-messages-validating-children-in-a-context-vi-d249) | callbacks-and-validations |
| 138 | [Migration files on disk: `from_dir` and `copy_migrations` (MI, D250)](connections-and-schema.md#138-migration-files-on-disk-fromdir-and-copymigrations-mi-d250) | connections-and-schema |
| 139 | [`query_constraints`, and a composite key with a NULL component (KQ, D251)](models-and-types.md#139-queryconstraints-and-a-composite-key-with-a-null-component-kq-d251) | models-and-types |
| 140 | [Association writers over a held target (AW, D252)](associations-loading.md#140-association-writers-over-a-held-target-aw-d252) | associations-loading |
| 141 | [Attribute predicates and `composed_of` assignment (AT, D254)](models-and-types.md#141-attribute-predicates-and-composedof-assignment-at-d254) | models-and-types |
| 142 | [Cache keys, `to_param` and secure passwords (BM, D255)](models-and-types.md#142-cache-keys-toparam-and-secure-passwords-bm-d255) | models-and-types |
| 143 | [Serialized documents: `serialize :content, type: Hash` (AT, D254)](models-and-types.md#143-serialized-documents-serialize-content-type-hash-at-d254) | models-and-types |
| 144 | [Write SQL, touches and the remaining STI rows (D262)](writes.md#144-write-sql-touches-and-the-remaining-sti-rows-d262) | writes |
| 145 | [Reading a graph before it is saved](associations-loading.md#145-reading-a-graph-before-it-is-saved) | associations-loading |
| 146 | [Precision and the attributes API (VI, D266)](models-and-types.md#146-precision-and-the-attributes-api-vi-d266) | models-and-types |
| 147 | [`dependent = restrict_with_error` (AG, D392)](associations-loading.md#147-dependent--restrictwitherror-ag-d392) | associations-loading |
| 148 | [A scope on one link of a `through` (AH, D393)](associations-loading.md#148-a-scope-on-one-link-of-a-through-ah-d393) | associations-loading |
| 149 | [Updating each row of a query through its callbacks (QR, D394)](callbacks-and-validations.md#149-updating-each-row-of-a-query-through-its-callbacks-qr-d394) | callbacks-and-validations |
| 150 | [Drafts from a record and table-name settings (D395)](writes.md#150-drafts-from-a-record-and-table-name-settings-d395) | writes |
| 151 | [Trimming a model's JSON (serializable_hash, D396)](models-and-types.md#151-trimming-a-models-json-serializablehash-d396) | models-and-types |
| 152 | [Nested entries as targets, and their add callbacks (AG, D392)](callbacks-and-validations.md#152-nested-entries-as-targets-and-their-add-callbacks-ag-d392) | callbacks-and-validations |
| 153 | [Statement names, cache events and the SQL log (IN, D398)](connections-and-schema.md#153-statement-names-cache-events-and-the-sql-log-in-d398) | connections-and-schema |
| 154 | [Unsaved records, translated names, and `belongs_to default:` (SR, D403)](associations-loading.md#154-unsaved-records-translated-names-and-belongsto-default-sr-d403) | associations-loading |
| 155 | [Protected environments (SR, D408)](connections-and-schema.md#155-protected-environments-sr-d408) | connections-and-schema |
| 156 | [A morph over a string id column (`id_text`, AH, D415)](associations-loading.md#156-a-morph-over-a-string-id-column-idtext-ah-d415) | associations-loading |
| 157 | [Preloading over rows that already carry the relation (`Row`, AH, D431)](associations-loading.md#157-preloading-over-rows-that-already-carry-the-relation-row-ah-d431) | associations-loading |
| 158 | [Nested attributes through `create_with` (`Query::create_with_nested`, CW, D495)](associations-loading.md#158-nested-attributes-through-createwith-querycreatewithnested-cw-d495) | associations-loading |
| 159 | [Reading a built row (`Built::read`, CW, D459)](associations-loading.md#159-reading-a-built-row-builtread-cw-d459) | associations-loading |
| 160 | [Association callbacks on built records, and `after_initialize` with the key (CB, D460)](callbacks-and-validations.md#160-association-callbacks-on-built-records-and-afterinitialize-with-the-key-cb-d460) | callbacks-and-validations |
| 161 | [Naming the second visit of an eager-loaded table (`reads_alias`, EA, D525)](associations-loading.md#161-naming-the-second-visit-of-an-eager-loaded-table-readsalias-ea-d525) | associations-loading |
| 162 | [A polymorphic reference's changes (PY, D530)](associations-loading.md#162-a-polymorphic-references-changes-py-d530) | associations-loading |
| 163 | [Through relations: a link-table filter and `inverse_of`](associations-loading.md#163-through-relations-a-link-table-filter-and-inverseof) | associations-loading |
| 164 | [Reporting `build` of a deprecated association (`build_on`, HP, D540)](associations-loading.md#164-reporting-build-of-a-deprecated-association-buildon-hp-d540) | associations-loading |
| 165 | [`alias_attribute`, `has_attribute` and a table alias for `from` (CB, D556, D700)](models-and-types.md#165-aliasattribute-hasattribute-and-a-table-alias-for-from-cb-d556-d700) | models-and-types |
| 166 | [Date parts, `extract` (CW, D561)](querying.md#166-date-parts-extract-cw-d561) | querying |
| 167 | [`CUBE`, `ROLLUP` and `GROUPING SETS` (AR, D566)](querying.md#167-cube-rollup-and-grouping-sets-ar-d566) | querying |
| 168 | [An extra value beside each record, with `eager_load` (AR, D567)](associations-loading.md#168-an-extra-value-beside-each-record-with-eagerload-ar-d567) | associations-loading |
| 169 | [A scope that narrows the select list, `reselect` and `merge_select` (MG, D458)](querying.md#169-a-scope-that-narrows-the-select-list-reselect-and-mergeselect-mg-d458) | querying |
| 170 | [Lateral joins, `join_lateral` (CW, D562)](querying.md#170-lateral-joins-joinlateral-cw-d562) | querying |
| 171 | [Named windows](querying.md#171-named-windows) | querying |
| 172 | [Refusing writes, `preventing_writes()` (ST, D1000)](connections-and-schema.md#172-refusing-writes-preventingwrites-st-d1000) | connections-and-schema |
| 173 | [Connection URLs as values, `DatabaseUrl` (ST, D1001)](connections-and-schema.md#173-connection-urls-as-values-databaseurl-st-d1001) | connections-and-schema |
| 174 | [Pool keys as values, `PoolSettings` (ST, D1002)](connections-and-schema.md#174-pool-keys-as-values-poolsettings-st-d1002) | connections-and-schema |
| 175 | [Case arms, grouping elements, row comparison and the rest of the expression kit](querying.md#175-case-arms-grouping-elements-row-comparison-and-the-rest-of-the-expression-kit) | querying |
| 176 | [Reference: batches, loaded rows, aliased joins and query flags](associations-loading.md#176-reference-batches-loaded-rows-aliased-joins-and-query-flags) | associations-loading |
| 177 | [The date of a timestamp, `date` (SA, D941)](querying.md#177-the-date-of-a-timestamp-date-sa-d941) | querying |
| 178 | [A bulk expression update without the `updated_at` stamp (SA, D941)](writes.md#178-a-bulk-expression-update-without-the-updatedat-stamp-sa-d941) | writes |
| 179 | [Left join a subquery, read its column without `Option` (SA, D942)](querying.md#179-left-join-a-subquery-read-its-column-without-option-sa-d942) | querying |
| 180 | [Cast to a decimal (SA, D943)](querying.md#180-cast-to-a-decimal-sa-d943) | querying |
| 182 | [hstore arrays, citext and bit strings (BE, D1030)](pg-types.md#182-hstore-arrays-citext-and-bit-strings-be-d1030) | pg-types |
| 183 | [Pool counters, flush, prepopulate and keepalive (BE, D1031, D1033)](connections-and-schema.md#183-pool-counters-flush-prepopulate-and-keepalive-be-d1031-d1033) | connections-and-schema |
| 185 | [Geometric and network values, text forms and arrays (SR, D792, D793)](pg-types.md#185-geometric-and-network-values-text-forms-and-arrays-sr-d792-d793) | pg-types |
| 186 | [Bit strings: text forms and the dump (SR, D794)](pg-types.md#186-bit-strings-text-forms-and-the-dump-sr-d794) | pg-types |
| 187 | [A table with an optimizer hint, `from_raw` (IN, D768)](connections-and-schema.md#187-a-table-with-an-optimizer-hint-fromraw-in-d768) | connections-and-schema |
| 188 | [Days between two dates, `days_between` (SR, D1963)](querying.md#188-days-between-two-dates-daysbetween-sr-d1963) | querying |
| 189 | [Trees, `descendants_of` and `ancestors_of` (SR, D1964)](querying.md#189-trees-descendantsof-and-ancestorsof-sr-d1964) | querying |
| 190 | [Blank-padded `char` columns, `char = N` (SR, D1965)](querying.md#190-blank-padded-char-columns-char--n-sr-d1965) | querying |
| 191 | [A deadlock victim retried, `TxOptions::retry` (SR, D789)](connections-and-schema.md#191-a-deadlock-victim-retried-txoptionsretry-sr-d789) | connections-and-schema |
| 192 | [Generated columns, `#[column(generated)]` (SR, D790)](connections-and-schema.md#192-generated-columns-columngenerated-sr-d790) | connections-and-schema |
| 193 | [Collation inside a query, `sql::collate` (SR, D791)](connections-and-schema.md#193-collation-inside-a-query-sqlcollate-sr-d791) | connections-and-schema |
| 195 | [SQLite connection options: directories, `database_exists`, shared cache (PY, D664)](connections-and-schema.md#195-sqlite-connection-options-directories-databaseexists-shared-cache-py-d664) | connections-and-schema |
| 196 | [Filtered binds in the SQL log (ST, D1010)](connections-and-schema.md#196-filtered-binds-in-the-sql-log-st-d1010) | connections-and-schema |
| 197 | [Preloading a scope that reads the owner (AH, D448)](associations-loading.md#197-preloading-a-scope-that-reads-the-owner-ah-d448) | associations-loading |
| 198 | [`Isolation::ReadUncommitted` on SQLite (PY, D666)](connections-and-schema.md#198-isolationreaduncommitted-on-sqlite-py-d666) | connections-and-schema |
| 199 | [Range functions and set operators (RF, D963)](pg-types.md#199-range-functions-and-set-operators-rf-d963) | pg-types |
| 200 | [Connection and driver settings](connections-and-schema.md#200-connection-and-driver-settings) | connections-and-schema |
| 201 | [PostgreSQL value types (RF, D960)](pg-types.md#201-postgresql-value-types-rf-d960) | pg-types |
| 202 | [Structure dump, load and purge (ST, D1003)](connections-and-schema.md#202-structure-dump-load-and-purge-st-d1003) | connections-and-schema |
| 203 | [SQLite connection config (ST, D1004)](connections-and-schema.md#203-sqlite-connection-config-st-d1004) | connections-and-schema |
| 204 | [Truncate a timestamp (SA, D944)](connections-and-schema.md#204-truncate-a-timestamp-sa-d944) | connections-and-schema |
| 205 | [Read a JSON key (SA, D945)](pg-types.md#205-read-a-json-key-sa-d945) | pg-types |
| 206 | [PostgreSQL intervals (RF, D961)](pg-types.md#206-postgresql-intervals-rf-d961) | pg-types |
| 207 | [Schema-qualified enum types (RF, D962)](pg-types.md#207-schema-qualified-enum-types-rf-d962) | pg-types |
| 208 | [Set a column from a subquery (SA, D947)](writes.md#208-set-a-column-from-a-subquery-sa-d947) | writes |
| 209 | [Generate a day series with a recursive CTE (SA, D948)](querying.md#209-generate-a-day-series-with-a-recursive-cte-sa-d948) | querying |
| 210 | [Infinity and BC dates (RF, D965)](pg-types.md#210-infinity-and-bc-dates-rf-d965) | pg-types |
| 211 | [Money sums and defaults (RF, D966)](pg-types.md#211-money-sums-and-defaults-rf-d966) | pg-types |
| 212 | [Serial and identity columns (RF, D967)](pg-types.md#212-serial-and-identity-columns-rf-d967) | pg-types |
| 213 | [Database tasks, create and drop (ST, D1005)](connections-and-schema.md#213-database-tasks-create-and-drop-st-d1005) | connections-and-schema |
| 214 | [Generated columns, stored and virtual (SA, D951)](connections-and-schema.md#214-generated-columns-stored-and-virtual-sa-d951) | connections-and-schema |
| 215 | [hstore keys and edits (RF, D969)](pg-types.md#215-hstore-keys-and-edits-rf-d969) | pg-types |
| 216 | [`strict_strings`: SQLite without double-quoted string literals (PY, D668)](connections-and-schema.md#216-strictstrings-sqlite-without-double-quoted-string-literals-py-d668) | connections-and-schema |
| 217 | [PostgreSQL extensions (SA, D953)](pg-types.md#217-postgresql-extensions-sa-d953) | pg-types |
| 218 | [PostgreSQL foreign tables (SA, D954)](pg-types.md#218-postgresql-foreign-tables-sa-d954) | pg-types |
| 219 | [PostgreSQL enum type DDL (SA, D955)](pg-types.md#219-postgresql-enum-type-ddl-sa-d955) | pg-types |
| 220 | [Collections of an unsaved owner (SA, D950)](associations-loading.md#220-collections-of-an-unsaved-owner-sa-d950) | associations-loading |
| 221 | [Geometric operators, NULLs and reflecting PostgreSQL types (RF, D971)](pg-types.md#221-geometric-operators-nulls-and-reflecting-postgresql-types-rf-d971) | pg-types |
| 222 | [A JSON column that may hold invalid text, `LenientJson` (IN, D773)](pg-types.md#222-a-json-column-that-may-hold-invalid-text-lenientjson-in-d773) | pg-types |
| 224 | [`ltree` columns and collation in the schema dump (ST, D1013)](pg-types.md#224-ltree-columns-and-collation-in-the-schema-dump-st-d1013) | pg-types |
| 225 | [Encrypted attributes: the model-level API](encryption.md#225-encrypted-attributes-the-model-level-api) | encryption |
| 226 | [Typed JSON reads, trimming, pinned values, raw conditions](pg-types.md#226-typed-json-reads-trimming-pinned-values-raw-conditions) | pg-types |
| 227 | [Aliased correlated subqueries, hstore edits, portable raw text](pg-types.md#227-aliased-correlated-subqueries-hstore-edits-portable-raw-text) | pg-types |
| 228 | [Full-text documents and advisory locks (HP, D1151, D1153)](pg-types.md#228-full-text-documents-and-advisory-locks-hp-d1151-d1153) | pg-types |
| 229 | [Encrypted attributes that ignore case (RF, D972)](encryption.md#229-encrypted-attributes-that-ignore-case-rf-d972) | encryption |
| 230 | [Encryption row tests: messages, properties, serializer, unencrypted data (RF, D973)](encryption.md#230-encryption-row-tests-messages-properties-serializer-unencrypted-data-rf-d973) | encryption |
| 231 | [Names added by other units, as the guide now states them (HP, D1154)](encryption.md#231-names-added-by-other-units-as-the-guide-now-states-them-hp-d1154) | encryption |
| 232 | [Ordering groups, and the model-level shortcuts](querying.md#232-ordering-groups-and-the-model-level-shortcuts) | querying |
| 233 | [Date arithmetic](querying.md#233-date-arithmetic) | querying |
| 234 | [Rounding a `Decimal`](querying.md#234-rounding-a-decimal) | querying |
| 235 | [Joining back to the table you started from](querying.md#235-joining-back-to-the-table-you-started-from) | querying |
| 236 | [A JSON array column, `Vec<Json<T>>` (IN, D774)](pg-types.md#236-a-json-array-column-vecjsont-in-d774) | pg-types |
| 237 | [Portable date parts, SQLite extract (SA, D956)](connections-and-schema.md#237-portable-date-parts-sqlite-extract-sa-d956) | connections-and-schema |
| 300 | [Relation-chain differential generator (ST, D1402)](differential-tests.md#300-relation-chain-differential-generator-st-d1402) | differential-tests |
| 301 | [Bulk-write differential generator (ST, D1403)](differential-tests.md#301-bulk-write-differential-generator-st-d1403) | differential-tests |
| 302 | [Schema-migration differential generator (ST, D1404)](differential-tests.md#302-schema-migration-differential-generator-st-d1404) | differential-tests |
| 303 | [Data steps in migrations: `run` and `run_with_down` (ST, D1407)](connections-and-schema.md#303-data-steps-in-migrations-run-and-runwithdown-st-d1407) | connections-and-schema |
| 304 | [Database tasks: typed `CREATE DATABASE`, task messages, SQLite root, forced purge (ST, D1408)](connections-and-schema.md#304-database-tasks-typed-create-database-task-messages-sqlite-root-forced-purge-st-d1408) | connections-and-schema |
| 305 | [Schema-qualified models with quoted parts (ST, D1410)](connections-and-schema.md#305-schema-qualified-models-with-quoted-parts-st-d1410) | connections-and-schema |
| 306 | [Corpus app `newsdesk`: multi-schema, collation, generated columns, error classes (ST, D1411)](differential-tests.md#306-corpus-app-newsdesk-multi-schema-collation-generated-columns-error-classes-st-d1411) | differential-tests |
| 307 | [Concurrency stress on PostgreSQL (ST, D1412)](differential-tests.md#307-concurrency-stress-on-postgresql-st-d1412) | differential-tests |
| 308 | [Roles and shards (ST, D1413)](connections-and-schema.md#308-roles-and-shards-st-d1413) | connections-and-schema |
| 309 | [Structure dump: schema selection and per-driver flags (ST, D1414)](connections-and-schema.md#309-structure-dump-schema-selection-and-per-driver-flags-st-d1414) | connections-and-schema |
| 311 | [Encryption rows, protected mode and custom codecs](encryption.md#311-encryption-rows-protected-mode-and-custom-codecs) | encryption |
| 312 | [Encrypted attributes by name, listeners and dump/load](encryption.md#312-encrypted-attributes-by-name-listeners-and-dumpload) | encryption |
| 313 | [Looking up legacy plaintext on a downcasing scheme](encryption.md#313-looking-up-legacy-plaintext-on-a-downcasing-scheme) | encryption |
| 314 | [The encryption plumbing: byte codecs, scopes in sync code, key providers](encryption.md#314-the-encryption-plumbing-byte-codecs-scopes-in-sync-code-key-providers) | encryption |
| 320 | [Listings: ranges, exclusion constraints, geometry and saved searches (CO, D1600-D1602)](pg-types.md#320-listings-ranges-exclusion-constraints-geometry-and-saved-searches-co-d1600-d1602) | pg-types |
| 321 | [Full-text extras: tsquery columns and operators (CO, D1603)](pg-types.md#321-full-text-extras-tsquery-columns-and-operators-co-d1603) | pg-types |
| 322 | [Network addresses: `inet`, `cidr`, `macaddr` (CO, D1604)](pg-types.md#322-network-addresses-inet-cidr-macaddr-co-d1604) | pg-types |
| 323 | [Interval arithmetic (CO, D1605)](pg-types.md#323-interval-arithmetic-co-d1605) | pg-types |
| 324 | [Money arithmetic (CO, D1607)](pg-types.md#324-money-arithmetic-co-d1607) | pg-types |
| 325 | [Bit-string operators (CO, D1608)](pg-types.md#325-bit-string-operators-co-d1608) | pg-types |
| 326 | [Geometry functions and relations (CO, D1609)](pg-types.md#326-geometry-functions-and-relations-co-d1609) | pg-types |
| 327 | [xml queries (CO, D1610)](pg-types.md#327-xml-queries-co-d1610) | pg-types |
| 328 | [Multiranges (CO, D1612)](pg-types.md#328-multiranges-co-d1612) | pg-types |
| 329 | [Range arrays and range value fidelity (CO, D1613)](pg-types.md#329-range-arrays-and-range-value-fidelity-co-d1613) | pg-types |
| 330 | [A row stream over a driver cursor, `stream(db)` (CM, D927)](querying.md#330-a-row-stream-over-a-driver-cursor-streamdb-cm-d927) | querying |
| 331 | [Row locks and optimistic locking across contexts (CM, D928)](differential-tests.md#331-row-locks-and-optimistic-locking-across-contexts-cm-d928) | differential-tests |
| 332 | [Nested, filtered and counted preloads across contexts (CM, D929)](differential-tests.md#332-nested-filtered-and-counted-preloads-across-contexts-cm-d929) | differential-tests |
| 333 | [Migrations and the runner across contexts (CM, D930)](differential-tests.md#333-migrations-and-the-runner-across-contexts-cm-d930) | differential-tests |
| 334 | [Filters, ordering and paging across contexts (CM, D931)](differential-tests.md#334-filters-ordering-and-paging-across-contexts-cm-d931) | differential-tests |
| 335 | [Column types across contexts (CM, D932)](differential-tests.md#335-column-types-across-contexts-cm-d932) | differential-tests |
| 336 | [Joins across contexts (CM, D1700)](differential-tests.md#336-joins-across-contexts-cm-d1700) | differential-tests |
| 337 | [Validations and write helpers across contexts (CM, D1701)](differential-tests.md#337-validations-and-write-helpers-across-contexts-cm-d1701) | differential-tests |
| 338 | [CTEs, set operations, windows and bulk writes across contexts (CM, D1702)](differential-tests.md#338-ctes-set-operations-windows-and-bulk-writes-across-contexts-cm-d1702) | differential-tests |
| 339 | [Soft delete and write hooks across contexts (CM, D1703)](differential-tests.md#339-soft-delete-and-write-hooks-across-contexts-cm-d1703) | differential-tests |
| 350 | [Composite `through`: `dependent = nullify` and a singular `set` (AR, D1314)](associations-loading.md#350-composite-through-dependent--nullify-and-a-singular-set-ar-d1314) | associations-loading |
| 352 | [`limit_per_parent`: the first `n` rows of each parent in one preload (AR, D1325)](associations-loading.md#352-limitperparent-the-first-n-rows-of-each-parent-in-one-preload-ar-d1325) | associations-loading |
| 353 | [`strict_loading`: rows that refuse a lazy association query (AR, D1326)](associations-loading.md#353-strictloading-rows-that-refuse-a-lazy-association-query-ar-d1326) | associations-loading |
| 354 | [Named rows: `#[derive(Row)]` for raw SQL and `#[projection]` with `select_as` (AR, D1336)](models-and-types.md#354-named-rows-deriverow-for-raw-sql-and-projection-with-selectas-ar-d1336) | models-and-types |
| 355 | [A `default_scope` that joins, and joining to a scoped model (AR, D1337, D1338)](querying.md#355-a-defaultscope-that-joins-and-joining-to-a-scoped-model-ar-d1337-d1338) | querying |
| 356 | [`default_eager_load`: the association comes from the scope's own join (AR, D1340)](associations-loading.md#356-defaulteagerload-the-association-comes-from-the-scopes-own-join-ar-d1340) | associations-loading |
| 357 | [`count_for`, a filtered `with_count` and a nested `with_count` (AR, D1341, D1342)](associations-loading.md#357-countfor-a-filtered-withcount-and-a-nested-withcount-ar-d1341-d1342) | associations-loading |
| 358 | [`strict_loading_n_plus_one`, and the mark reaching nested includes (AR, D1343)](associations-loading.md#358-strictloadingnplusone-and-the-mark-reaching-nested-includes-ar-d1343) | associations-loading |
| 370 | [Typed `CREATE DATABASE` options (AG, D1368)](connections-and-schema.md#370-typed-create-database-options-ag-d1368) | connections-and-schema |
| 400 | [Typed full-text search (PY, D679)](pg-types.md#400-typed-full-text-search-py-d679) | pg-types |
| 401 | [Event-sourced projections: windows, causation chains, buckets (PY, D1550)](querying.md#401-event-sourced-projections-windows-causation-chains-buckets-py-d1550) | querying |
| 402 | [Money: Decimal columns, rounding modes, FX tables (PY, D1551)](pg-types.md#402-money-decimal-columns-rounding-modes-fx-tables-py-d1551) | pg-types |
| 410 | [Row-value ordering, the keyset predicate (HP, D1155)](querying.md#410-row-value-ordering-the-keyset-predicate-hp-d1155) | querying |
| 411 | [Numeric promotion: decimal × integer, and integers of different widths (HP, D1156)](querying.md#411-numeric-promotion-decimal--integer-and-integers-of-different-widths-hp-d1156) | querying |
| 412 | [The three limits closed: integer × decimal, `eq`/`ne` across widths, decimal against `f64` (HP, D1157)](querying.md#412-the-three-limits-closed-integer--decimal-eqne-across-widths-decimal-against-f64-hp-d1157) | querying |
| 413 | [Mixed integer widths in arithmetic, decimal and `f64` literals (HP, D1158)](querying.md#413-mixed-integer-widths-in-arithmetic-decimal-and-f64-literals-hp-d1158) | querying |
| 414 | [Typed operator traits in the prelude (HP, D1160)](pg-types.md#414-typed-operator-traits-in-the-prelude-hp-d1160) | pg-types |
| 420 | [`unscope(:group)` on a grouped query, and a relation scope that groups (EA, D704)](associations-loading.md#420-unscopegroup-on-a-grouped-query-and-a-relation-scope-that-groups-ea-d704) | associations-loading |
| 421 | [A scoped link read twice by a `through` chain (EA, D705)](associations-loading.md#421-a-scoped-link-read-twice-by-a-through-chain-ea-d705) | associations-loading |
| 422 | [`hstore` columns: stores, arrays and store accessors (EA, D706)](pg-types.md#422-hstore-columns-stores-arrays-and-store-accessors-ea-d706) | pg-types |
| 423 | [Geometric columns read as Rails reads them (EA, D707)](pg-types.md#423-geometric-columns-read-as-rails-reads-them-ea-d707) | pg-types |
| 424 | [Hstore values cast, serialize and take a coder (EA, D708)](pg-types.md#424-hstore-values-cast-serialize-and-take-a-coder-ea-d708) | pg-types |
| 425 | [Range columns read and write as Rails' do (EA, D709)](pg-types.md#425-range-columns-read-and-write-as-rails-do-ea-d709) | pg-types |
| 426 | [`#[cte]`: a common table as a type (EA, D710)](querying.md#426-cte-a-common-table-as-a-type-ea-d710) | querying |
| 427 | [A counter cache over a composite foreign key (EA, D711)](associations-loading.md#427-a-counter-cache-over-a-composite-foreign-key-ea-d711) | associations-loading |
| 428 | [Range text and time zones (EA, D712-D714)](pg-types.md#428-range-text-and-time-zones-ea-d712-d714) | pg-types |
| 430 | [Raw statements: an empty read keeps its columns, `exec_query`, `insert` (IN, D776)](querying.md#430-raw-statements-an-empty-read-keeps-its-columns-execquery-insert-in-d776) | querying |
| 431 | [Lenient `UuidAttr` and `ArrayAttr<T>` casts (IN, D777)](models-and-types.md#431-lenient-uuidattr-and-arrayattrt-casts-in-d777) | models-and-types |
| 432 | [`quoting`: `quote`, `quote_string`, `type_cast`, the wide-integer guard (IN, D778)](models-and-types.md#432-quoting-quote-quotestring-typecast-the-wide-integer-guard-in-d778) | models-and-types |
| 433 | [Timestamp, datetime and decimal arrays (D779)](pg-types.md#433-timestamp-datetime-and-decimal-arrays-d779) | pg-types |
| 434 | [Arrays with NULL elements (D780)](pg-types.md#434-arrays-with-null-elements-d780) | pg-types |
| 435 | [Two-dimensional arrays (D781)](pg-types.md#435-two-dimensional-arrays-d781) | pg-types |
| 436 | [Native PostgreSQL enums (D782, D783)](pg-types.md#436-native-postgresql-enums-d782-d783) | pg-types |
| 437 | [`columns_for_distinct` (D785)](querying.md#437-columnsfordistinct-d785) | querying |
| 438 | [`distinct_on` (D786)](querying.md#438-distincton-d786) | querying |
| 439 | [`allow_retry` on statement events (D787)](connections-and-schema.md#439-allowretry-on-statement-events-d787) | connections-and-schema |
| 450 | [A record that is not stored yet (SX, D1111-D1113)](writes.md#450-a-record-that-is-not-stored-yet-sx-d1111-d1113) | writes |
| 451 | [Connection URL corners (SX, D1114)](connections-and-schema.md#451-connection-url-corners-sx-d1114) | connections-and-schema |
| 452 | [Structure dump and load (SX, D1115)](connections-and-schema.md#452-structure-dump-and-load-sx-d1115) | connections-and-schema |
| 453 | [A JSON, CTE, window and bulk-write workout (SX, D1116)](differential-tests.md#453-a-json-cte-window-and-bulk-write-workout-sx-d1116) | differential-tests |
| 454 | [STI, encrypted columns, counters and callbacks together (SX, D1118)](encryption.md#454-sti-encrypted-columns-counters-and-callbacks-together-sx-d1118) | encryption |
| 455 | [Named types you meet in signatures (SX, D1121)](models-and-types.md#455-named-types-you-meet-in-signatures-sx-d1121) | models-and-types |
| 456 | [The other PostgreSQL operator traits (SX, D1130)](pg-types.md#456-the-other-postgresql-operator-traits-sx-d1130) | pg-types |
| 480 | [Nested `while_preventing_writes(false)` (SR, D1650)](connections-and-schema.md#480-nested-whilepreventingwritesfalse-sr-d1650) | connections-and-schema |
| 481 | [Pool preconnect and max_age jitter (SR, D1651)](connections-and-schema.md#481-pool-preconnect-and-maxage-jitter-sr-d1651) | connections-and-schema |
| 482 | [connected_to(role) (SR, D1652)](connections-and-schema.md#482-connectedtorole-sr-d1652) | connections-and-schema |
| 483 | [Per-role pool sizes (SR, D1653)](connections-and-schema.md#483-per-role-pool-sizes-sr-d1653) | connections-and-schema |
| 490 | [Locale switching for validation and error messages (BE, D1039)](connections-and-schema.md#490-locale-switching-for-validation-and-error-messages-be-d1039) | connections-and-schema |
| 500 | [Adapter odds and ends (D788)](connections-and-schema.md#500-adapter-odds-and-ends-d788) | connections-and-schema |
| 501 | [Infinity strings (D1825)](pg-types.md#501-infinity-strings-d1825) | pg-types |
| 502 | [Money casts, network dirty tracking (D1826, D791)](pg-types.md#502-money-casts-network-dirty-tracking-d1826-d791) | pg-types |
| 503 | [PostgreSQL index operator classes](pg-types.md#503-postgresql-index-operator-classes) | pg-types |
| 510 | [DISTINCT with ORDER BY on another column](querying.md#510-distinct-with-order-by-on-another-column) | querying |
| 511 | [Truncating tables](connections-and-schema.md#511-truncating-tables) | connections-and-schema |
| 512 | [Editing an array column (ST, D1420)](pg-types.md#512-editing-an-array-column-st-d1420) | pg-types |
| 513 | [Times with an offset (ST, D1424)](querying.md#513-times-with-an-offset-st-d1424) | querying |
| 515 | [`tsvector` and domain columns (AH, D1250)](pg-types.md#515-tsvector-and-domain-columns-ah-d1250) | pg-types |
| 516 | [SQLite connection settings (RF, D970)](connections-and-schema.md#516-sqlite-connection-settings-rf-d970) | connections-and-schema |
| 519 | [Reflection round trip (RF, D978)](connections-and-schema.md#519-reflection-round-trip-rf-d978) | connections-and-schema |
| 520 | [Numericality options and the order of validation errors (XF, D1850)](callbacks-and-validations.md#520-numericality-options-and-the-order-of-validation-errors-xf-d1850) | callbacks-and-validations |
| 521 | [Another stored text for a variant: `#[also("..")]` (XF, D1872)](models-and-types.md#521-another-stored-text-for-a-variant-also-xf-d1872) | models-and-types |
| 522 | [Lossy plaintext, SQLite pragma values (XB, D1833)](encryption.md#522-lossy-plaintext-sqlite-pragma-values-xb-d1833) | encryption |
| 523 | [A ledger of text versions (XA, D1832)](connections-and-schema.md#523-a-ledger-of-text-versions-xa-d1832) | connections-and-schema |
| 524 | [Association corpus findings: guild, estate, archive (XI, D1841)](associations-loading.md#524-association-corpus-findings-guild-estate-archive-xi-d1841) | associations-loading |
| 525 | [Time-zone-aware attributes (XG, D1838)](models-and-types.md#525-time-zone-aware-attributes-xg-d1838) | models-and-types |
| 526 | [The column cache: `columns_hash`, `reset_column_information`, dump (XG, D1906)](connections-and-schema.md#526-the-column-cache-columnshash-resetcolumninformation-dump-xg-d1906) | connections-and-schema |
| 527 | [Association extensions through the proxy, `size` of any collection (XG, D1927)](associations-loading.md#527-association-extensions-through-the-proxy-size-of-any-collection-xg-d1927) | associations-loading |
| 528 | [Query-log tags on COMMIT and ROLLBACK (XB, D1941)](connections-and-schema.md#528-query-log-tags-on-commit-and-rollback-xb-d1941) | connections-and-schema |
| 529 | [update_attribute, toggle!, increment! (XB, D1932)](writes.md#529-update_attribute-toggle-increment-xb-d1932) | writes |
| 530 | [Blank secure tokens (XB, D2100)](models-and-types.md#530-blank-secure-tokens-xb-d2100) | models-and-types |
| 531 | [`serial`, `ltree`, and a schema in an index name (XC, D1834)](migrations.md#531-serial-ltree-and-a-schema-in-an-index-name-xc-d1834) | migrations |
| 532 | [Roles: `Routed::transaction` and `DatabaseSelector` (XC, D1853)](connections-and-schema.md#532-roles-routedtransaction-and-databaseselector-xc-d1853) | connections-and-schema |
| 533 | [Callback order, `prepend`, and halting (XC, D1917)](callbacks-and-validations.md#533-callback-order-prepend-and-halting-xc-d1917) | callbacks-and-validations |
| 534 | [`store` over a text column and a NULL `serialize` (XC, D1924)](models-and-types.md#534-store-over-a-text-column-and-a-null-serialize-xc-d1924) | models-and-types |
| 535 | [Numericality order, `in_range`, and `when` / `unless` on a field (XC, D2200)](callbacks-and-validations.md#535-numericality-order-in_range-and-when-unless-on-a-field-xc-d2200) | callbacks-and-validations |
| 536 | [`default_timezone`: local wall time (XF, D2500)](connections-and-schema.md#536-default_timezone-local-wall-time-xf-d2500) | connections-and-schema |



| 538 | [Constraint names are Rails' (XC, D1934)](migrations.md#538-constraint-names-are-rails-xc-d1934) | migrations |
| 537 | [`normalizes` with `apply_to_nil` (XA, D2001)](writes.md#537-normalizes-with-apply_to_nil-xa-d2001) | writes |

| 540 | [Function and sequence defaults: `default_function` (XB, D2103)](models-and-types.md#540-function-and-sequence-defaults-default_function-xb-d2103) | models-and-types |

| 541 | [`references` types and `change_column` nullability (XC, D2203, D2204)](migrations.md#541-references-types-and-change_column-nullability-xc-d2203-d2204) | migrations |
| 539 | [`dependent = delete` on a polymorphic reference (XC, D2202)](associations-loading.md#539-dependent--delete-on-a-polymorphic-reference-xc-d2202) | associations-loading |

| 542 | [Saved changes, inherited and skipped callbacks, destroy order (XI, D1925)](callbacks-and-validations.md#542-saved-changes-inherited-and-skipped-callbacks-destroy-order-xi-d1925) | callbacks-and-validations |
| 543 | [`decimal(p, s)` rounds on assignment (XF, D2503)](models-and-types.md#543-decimalp-s-rounds-on-assignment-xf-d2503) | models-and-types |
| 544 | [Rollback callbacks run once per row (XB, D2105)](callbacks-and-validations.md#544-rollback-callbacks-run-once-per-row-xb-d2105) | callbacks-and-validations |
| 545 | [The password reset token (XB, D2107)](models-and-types.md#545-the-password-reset-token-xb-d2107) | models-and-types |
| 550 | [Polymorphic `has_many` on a single-table-inheritance subtype (XE, D1836)](associations-loading.md#550-polymorphic-hasmany-on-a-single-table-inheritance-subtype-xe-d1836) | associations-loading |
| 546 | [Callback order that follows declaration order (XE, D1836)](callbacks-and-validations.md#546-callback-order-that-follows-declaration-order-xe-d1836) | callbacks-and-validations |
| 547 | [`create_or_find_by` and a failed validation (XE, D1893)](writes.md#547-createorfindby-and-a-failed-validation-xe-d1893) | writes |
| 548 | [Partial records: the key, `read`, `present`, and Rails' message (XE, D1915)](querying.md#548-partial-records-the-key-read-present-and-rails-message-xe-d1915) | querying |
| 549 | [`has_many :through` writes and `source_type` as Rails (XE, D1929)](associations-loading.md#549-hasmany-through-writes-and-sourcetype-as-rails-xe-d1929) | associations-loading |

| 551 | [Message catalogs: formats, `%{value}`, `%{model}`, scopes and plural names (XI, D2800)](callbacks-and-validations.md#551-message-catalogs-formats-value-model-scopes-and-plural-names-xi-d2800) | callbacks-and-validations |

| 552 | [Booleans in DDL, and comments on SQLite (XC, D2206)](migrations.md#552-booleans-in-ddl-and-comments-on-sqlite-xc-d2206) | migrations |

| 553 | [Commit callback order: `run_after_transaction_callbacks_in_order_defined` (XB, D2108)](callbacks-and-validations.md#553-commit-callback-order-run_after_transaction_callbacks_in_order_defined-xb-d2108) | callbacks-and-validations |
| 554 | [A text enum whose key is not its stored text: `#[label]` (XI, D2801)](models-and-types.md#554-a-text-enum-whose-key-is-not-its-stored-text-label-xi-d2801) | models-and-types |

| 555 | [Promises chained with `then` (XB, D2110)](querying.md#555-promises-chained-with-then-xb-d2110) | querying |
| 565 | [A partial unique index as the upsert target, and a given `created_at` (XA, D2005)](writes.md#565-a-partial-unique-index-as-the-upsert-target-and-a-given-created_at-xa-d2005) | writes |
| 556 | [`reload` keeps strict loading (XB, D2111)](associations-loading.md#556-reload-keeps-strict-loading-xb-d2111) | associations-loading |
| 557 | [`clear_changes()`: Rails' `clear_changes_information` (XI, D2802)](writes.md#557-clear_changes-rails-clear_changes_information-xi-d2802) | writes |
| 558 | [A store that clears to NULL: `AsText<Serialized<T>>` (XB, D2113)](models-and-types.md#558-a-store-that-clears-to-null-astextserializedt-xb-d2113) | models-and-types |

| 559 | [An around callback that does not yield, and when a parent is touched (XC, D2207)](callbacks-and-validations.md#559-an-around-callback-that-does-not-yield-and-when-a-parent-is-touched-xc-d2207) | callbacks-and-validations |
| 560 | [Turning strict loading off, and `strict_loading_mode` (XB, D2114)](associations-loading.md#560-turning-strict-loading-off-and-strict_loading_mode-xb-d2114) | associations-loading |
| 561 | [`stored_attributes` and reading a store by key (XB, D2115)](models-and-types.md#561-stored_attributes-and-reading-a-store-by-key-xb-d2115) | models-and-types |
| 562 | [Nested transactions and failing callbacks (XB, D2116)](writes.md#562-nested-transactions-and-failing-callbacks-xb-d2116) | writes |
| 563 | [Grouped `offset` and calculations over joins and eager loads (XB, D2117)](querying.md#563-grouped-offset-and-calculations-over-joins-and-eager-loads-xb-d2117) | querying |
| 564 | [`DecimalAttr`, `BooleanAttr`, `DateAttr`, `JsonAttr`: the types Rails names (XI, D2803)](models-and-types.md#564-decimalattr-booleanattr-dateattr-jsonattr-the-types-rails-names-xi-d2803) | models-and-types |
| 566 | [A coded column writes NULL for its default (XB, D2118)](models-and-types.md#566-a-coded-column-writes-null-for-its-default-xb-d2118) | models-and-types |

| 567 | [`counter_cache` with `touch` touches in the counter's `UPDATE` (XC, D2208)](associations-loading.md#567-countercache-with-touch-touches-in-the-counters-update-xc-d2208) | associations-loading |

| 568 | [Decimals: projections take the column's scale, `numericality` takes a `Decimal` (XI, D2804)](models-and-types.md#568-decimals-projections-take-the-columns-scale-numericality-takes-a-decimal-xi-d2804) | models-and-types |
| 569 | [A `has_one` dependent acts only on a row that exists (XC, D2210)](associations-loading.md#569-a-hasone-dependent-acts-only-on-a-row-that-exists-xc-d2210) | associations-loading |
| 570 | [`allow_nil`, `allow_blank` and `strict` beside the rules of a field (XI, D2805)](callbacks-and-validations.md#570-allow_nil-allow_blank-and-strict-beside-the-rules-of-a-field-xi-d2805) | callbacks-and-validations |
| 571 | [Asserting on the statements a block sends: `assert_queries_count` (D2702)](fixtures.md#571-asserting-on-the-statements-a-block-sends-assert_queries_count-d2702) | fixtures |
| 582 | [Copying a SQLite table: `copy_table` (XB, D2138)](connections-and-schema.md#582-copying-a-sqlite-table-copy_table-xb-d2138) | connections-and-schema |
| 583 | [The model a fixture file is loaded as: `table_as` (XB, D2137)](fixtures.md#583-the-model-a-fixture-file-is-loaded-as-table_as-xb-d2137) | fixtures |
| 584 | [`frozen_encryption` as a context property (XB, D2139)](encryption.md#584-frozen_encryption-as-a-context-property-xb-d2139) | encryption |
| 585 | [`strict_loading = false`, the mode predicates and the violation message (XI, D2807)](associations-loading.md#585-strict_loading--false-the-mode-predicates-and-the-violation-message-xi-d2807) | associations-loading |
| 586 | [Asking a model about its family: `sti_name`, `base_class_name` (XB, D2141)](models-and-types.md#586-asking-a-model-about-its-family-sti_name-base_class_name-xb-d2141) | models-and-types |
| 587 | [`references` and `eager_loading?`: a `includes(..)` that the query names becomes a join (XC, D2222)](associations-loading.md#587-references-and-eager_loading-a-with-that-the-query-names-becomes-a-join-xc-d2222) | associations-loading |
| 588 | [Raw SQL text in order, joins and `from` (XC, D2216, D2218, D2220, D2221)](associations-loading.md#588-raw-sql-text-in-order-joins-and-from-xc-d2216-d2218-d2220-d2221) | associations-loading |
| 589 | [`unprepared_statement`: one scope without prepared statements (XB, D2146)](connections-and-schema.md#589-unprepared_statement-one-scope-without-prepared-statements-xb-d2146) | connections-and-schema |
| 590 | [A held connection verifies itself before a statement it cannot retry (XB, D2151)](connections-and-schema.md#590-a-held-connection-verifies-itself-before-a-statement-it-cannot-retry-xb-d2151) | connections-and-schema |
| 591 | [Reference: the remaining public names (D3817)](models-and-types.md#591-reference-the-remaining-public-names-d3817) | models-and-types |
| 592 | [Reference: the remaining public names (D3817)](encryption.md#592-reference-the-remaining-public-names-d3817) | encryption |
| 593 | [Reference: the remaining public names (D3817)](connections-and-schema.md#593-reference-the-remaining-public-names-d3817) | connections-and-schema |
| 594 | [Reference: the remaining public names (D3817)](callbacks-and-validations.md#594-reference-the-remaining-public-names-d3817) | callbacks-and-validations |
| 595 | [Reference: the remaining public names (D3817)](querying.md#595-reference-the-remaining-public-names-d3817) | querying |
| 596 | [Reference: the remaining public names (D3817)](fixtures.md#596-reference-the-remaining-public-names-d3817) | fixtures |
| 597 | [Reference: the remaining public names (D3817)](associations-loading.md#597-reference-the-remaining-public-names-d3817) | associations-loading |
| 598 | [Reference: the remaining public names (D3817)](migrations.md#598-reference-the-remaining-public-names-d3817) | migrations |
| 599 | [Reference: the remaining public names (D3817)](writes.md#599-reference-the-remaining-public-names-d3817) | writes |
