# The loco-orm guide

Start with [basics](basics.md), then [querying](querying.md). Every page but this one is a doctest (`cargo test -p loco-orm --features guide --doc`).
Sections of the topic pages keep the numbers they were first written under; the table below finds the page.

## Where a new section goes

Pick the page by topic (the table below), never `querying.md` by default: reading and expressions go to `querying.md`; association declarations and loading to `associations-loading.md`; creating, updating and deleting to `writes.md`; callbacks and validations to `callbacks-and-validations.md`; STI, keys, enums, numeric and serialized types to `models-and-types.md`; PostgreSQL-only types and operators to `pg-types.md`; connections, pools, schema, dump, tasks and the SQL log to `connections-and-schema.md`; encryption to `encryption.md`; cross-context workloads to `differential-tests.md`. Number the section with the next free number: the highest `§N` in the table below, plus one (check `index.md` right before you push; if two units pick the same number the later merge renumbers its own). Append it at the end of the page, as `## N. Title`, and add its row to that table.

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
| 42 | [A has_one through a polymorphic join](associations-loading.md#42-a-has_one-through-a-polymorphic-join) | associations-loading |
| 43 | [Association scopes, many-to-many, dependent through, nested through](associations-loading.md#43-association-scopes-many-to-many-dependent-through-nested-through) | associations-loading |
| 44 | [Dependents and counter caches across a relation](associations-loading.md#44-dependents-and-counter-caches-across-a-relation) | associations-loading |
| 45 | [Unique values and validation contexts](callbacks-and-validations.md#45-unique-values-and-validation-contexts) | callbacks-and-validations |
| 46 | [Preloading through a has_one, and a missing owner](associations-loading.md#46-preloading-through-a-has_one-and-a-missing-owner) | associations-loading |
| 47 | [Stamps, quiet writes, returned keys and schema tables](connections-and-schema.md#47-stamps-quiet-writes-returned-keys-and-schema-tables) | connections-and-schema |
| 48 | [Reading the other side without a query: inverse_of](associations-loading.md#48-reading-the-other-side-without-a-query-inverse_of) | associations-loading |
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
| 59 | [Dirty tracking and `create_with`](writes.md#59-dirty-tracking-and-create_with) | writes |
| 60 | [Nested attributes: saving what a form sends](writes.md#60-nested-attributes-saving-what-a-form-sends) | writes |
| 61 | [Single-table inheritance, second pass: associations, `widen`, bulk writes](associations-loading.md#61-single-table-inheritance-second-pass-associations-widen-bulk-writes) | associations-loading |
| 62 | [Callback chains](callbacks-and-validations.md#62-callback-chains) | callbacks-and-validations |
| 63 | [Collection writes and many-to-many](associations-loading.md#63-collection-writes-and-many-to-many) | associations-loading |
| 64 | [Schema dump and database tasks](connections-and-schema.md#64-schema-dump-and-database-tasks) | connections-and-schema |
| 65 | [Batches as relations, and queries that load in the background](querying.md#65-batches-as-relations-and-queries-that-load-in-the-background) | querying |
| 66 | [Deprecated associations, scoping blocks and events](associations-loading.md#66-deprecated-associations-scoping-blocks-and-events) | associations-loading |
| 67 | [Bulk writes on the pool, records as rows, one upsert `set`](connections-and-schema.md#67-bulk-writes-on-the-pool-records-as-rows-one-upsert-set) | connections-and-schema |
| 68 | [`composed_of`, `implicit_order_column` and `alias_attribute`](models-and-types.md#68-composed_of-implicit_order_column-and-alias_attribute) | models-and-types |
| 69 | [Forcing, clearing and locking a changed column](writes.md#69-forcing-clearing-and-locking-a-changed-column) | writes |
| 70 | [Autosave graphs: collections, stored children, unsaved parents](associations-loading.md#70-autosave-graphs-collections-stored-children-unsaved-parents) | associations-loading |
| 71 | [Counter updates: `update_counters`, `increment_counter`, `reset_counters`](writes.md#71-counter-updates-update_counters-increment_counter-reset_counters) | writes |
| 72 | [`annotate` and `create_all`](writes.md#72-annotate-and-create_all) | writes |
| 73 | [Finding several rows by key: `find_many`](querying.md#73-finding-several-rows-by-key-find_many) | querying |
| 74 | [`belongs_to` with `dependent`, and preloads over many keys](associations-loading.md#74-belongs_to-with-dependent-and-preloads-over-many-keys) | associations-loading |
| 75 | [Relation state: `size`, `many`, `load`](querying.md#75-relation-state-size-many-load) | querying |
| 76 | [Finder and calculation recipes](querying.md#76-finder-and-calculation-recipes) | querying |
| 77 | [Composing relations: `or`, `merge`, `unscope`, `abs`](querying.md#77-composing-relations-or-merge-unscope-abs) | querying |
| 78 | [`eager_load`: one JOINed statement](associations-loading.md#78-eager_load-one-joined-statement) | associations-loading |
| 79 | [`to_sql`, grouped and joined `update_all`, row values](writes.md#79-to_sql-grouped-and-joined-update_all-row-values) | writes |
| 80 | [`destroy` on a has_many collection](associations-loading.md#80-destroy-on-a-has_many-collection) | associations-loading |
| 81 | [Persistence recipes](writes.md#81-persistence-recipes) | writes |
| 82 | [Through collections: the key a join row stores, and a scope over a default scope](associations-loading.md#82-through-collections-the-key-a-join-row-stores-and-a-scope-over-a-default-scope) | associations-loading |
| 83 | [Finder recipes: self-joins, raw finders, membership](querying.md#83-finder-recipes-self-joins-raw-finders-membership) | querying |
| 84 | [`relations_test` remainder](querying.md#84-relations_test-remainder) | querying |
| 85 | [Counting and listing over an eager load](associations-loading.md#85-counting-and-listing-over-an-eager-load) | associations-loading |
| 86 | [A delete with dependents is all or nothing](associations-loading.md#86-a-delete-with-dependents-is-all-or-nothing) | associations-loading |
| 87 | [Preloading rows you already hold](associations-loading.md#87-preloading-rows-you-already-hold) | associations-loading |
| 88 | [Bulk writes through a relation, `record_timestamps`, and shared parents](associations-loading.md#88-bulk-writes-through-a-relation-record_timestamps-and-shared-parents) | associations-loading |
| 89 | [Composite primary keys](models-and-types.md#89-composite-primary-keys) | models-and-types |
| 90 | [Dependent cascades that come back, and batches with a bound](associations-loading.md#90-dependent-cascades-that-come-back-and-batches-with-a-bound) | associations-loading |
| 91 | [An explicit lock version, `touch` on a polymorphic reference, stamps before hooks](associations-loading.md#91-an-explicit-lock-version-touch-on-a-polymorphic-reference-stamps-before-hooks) | associations-loading |
| 92 | [A table the chain reads twice](querying.md#92-a-table-the-chain-reads-twice) | querying |
| 93 | [Integer-backed enums](models-and-types.md#93-integer-backed-enums) | models-and-types |
| 94 | [Commit and rollback callbacks that fail, `BEGIN IMMEDIATE`](callbacks-and-validations.md#94-commit-and-rollback-callbacks-that-fail-begin-immediate) | callbacks-and-validations |
| 95 | [`unscope` of annotations and grouping, `HAVING` on a plain query](querying.md#95-unscope-of-annotations-and-grouping-having-on-a-plain-query) | querying |
| 96 | [A through writer reads its link with the link's scope](associations-loading.md#96-a-through-writer-reads-its-link-with-the-links-scope) | associations-loading |
| 97 | [Scoped relations under an alias, and a relation joined twice](querying.md#97-scoped-relations-under-an-alias-and-a-relation-joined-twice) | querying |
| 98 | [`excluding`, `in_order_of`, and a composite-key bulk delete](writes.md#98-excluding-in_order_of-and-a-composite-key-bulk-delete) | writes |
| 99 | [Counters on a polymorphic reference, merged `from` and aliased joins](associations-loading.md#99-counters-on-a-polymorphic-reference-merged-from-and-aliased-joins) | associations-loading |
| 100 | [A model, then the columns the statement added](querying.md#100-a-model-then-the-columns-the-statement-added) | querying |
| 101 | [`new`, `build` and `first_or_initialize` on a relation, `find_or_create_by` that survives a race](writes.md#101-new-build-and-first_or_initialize-on-a-relation-find_or_create_by-that-survives-a-race) | writes |
| 102 | [Deleting join rows moves the join's counter, `numericality`](callbacks-and-validations.md#102-deleting-join-rows-moves-the-joins-counter-numericality) | callbacks-and-validations |
| 103 | [A draft that reads back, and a hook that writes](writes.md#103-a-draft-that-reads-back-and-a-hook-that-writes) | writes |
| 104 | [A relation scope that removes the default scope](associations-loading.md#104-a-relation-scope-that-removes-the-default-scope) | associations-loading |
| 105 | [A through that keeps a count, writes a polymorphic source, and unscopes](associations-loading.md#105-a-through-that-keeps-a-count-writes-a-polymorphic-source-and-unscopes) | associations-loading |
| 106 | [A scope that reorders](querying.md#106-a-scope-that-reorders) | querying |
| 107 | [Preloading rows you already hold, and what a preloader here does not do](associations-loading.md#107-preloading-rows-you-already-hold-and-what-a-preloader-here-does-not-do) | associations-loading |
| 108 | [Relations over a composite key](models-and-types.md#108-relations-over-a-composite-key) | models-and-types |
| 109 | [A preloader over rows you hold, and an optional polymorphic reference](associations-loading.md#109-a-preloader-over-rows-you-hold-and-an-optional-polymorphic-reference) | associations-loading |
| 110 | [`through` in a graph, where an autosave runs, association callbacks](callbacks-and-validations.md#110-through-in-a-graph-where-an-autosave-runs-association-callbacks) | callbacks-and-validations |
| 114 | [A table read twice by `eager_load`, and joins inside relation scopes](associations-loading.md#114-a-table-read-twice-by-eager_load-and-joins-inside-relation-scopes) | associations-loading |
| 115 | [Soft delete](writes.md#115-soft-delete) | writes |
| 116 | [Transaction options, timeouts, lazy transactions](connections-and-schema.md#116-transaction-options-timeouts-lazy-transactions) | connections-and-schema |
| 117 | [Default scopes, `create_with`, `rewhere`, `unscope` and `extending`](querying.md#117-default-scopes-create_with-rewhere-unscope-and-extending) | querying |
| 118 | [Reflection is a value, and an extension is a trait](connections-and-schema.md#118-reflection-is-a-value-and-an-extension-is-a-trait) | connections-and-schema |
| 119 | [Rows that cannot be written, values that tidy themselves, tokens, and touches that wait](writes.md#119-rows-that-cannot-be-written-values-that-tidy-themselves-tokens-and-touches-that-wait) | writes |
| 120 | [What loco-orm refuses that Rails refuses](callbacks-and-validations.md#120-what-loco-orm-refuses-that-rails-refuses) | callbacks-and-validations |
| 121 | [Model-level validation, `valid()` and `validates_associated`](callbacks-and-validations.md#121-model-level-validation-valid-and-validates_associated) | callbacks-and-validations |
| 122 | [Nested habtm, `set_ids` in the update, polymorphic columns, aggregates](associations-loading.md#122-nested-habtm-set_ids-in-the-update-polymorphic-columns-aggregates) | associations-loading |
| 125 | [Conditional DDL, constraints, comments, bulk alters and table names in migrations](connections-and-schema.md#125-conditional-ddl-constraints-comments-bulk-alters-and-table-names-in-migrations) | connections-and-schema |
| 126 | [Query logs, annotate, the statement cache and index-aware uniqueness](connections-and-schema.md#126-query-logs-annotate-the-statement-cache-and-index-aware-uniqueness) | connections-and-schema |
| 127 | [`disable_joins`: a `through` read one statement per link](associations-loading.md#127-disable_joins-a-through-read-one-statement-per-link) | associations-loading |
| 128 | [Delegated types, typed events, and what Rails reads from strings](models-and-types.md#128-delegated-types-typed-events-and-what-rails-reads-from-strings) | models-and-types |
| 129 | [Batches ordered per column, `explain`, a join inside `from_query`](querying.md#129-batches-ordered-per-column-explain-a-join-inside-from_query) | querying |
| 130 | [Index and enum renames, timestamp checks, extensions, virtual tables and more migration DDL](connections-and-schema.md#130-index-and-enum-renames-timestamp-checks-extensions-virtual-tables-and-more-migration-ddl) | connections-and-schema |
| 131 | [Dirty-tracking remainders, raw connections, optimizer hints and `LIKE` escapes](connections-and-schema.md#131-dirty-tracking-remainders-raw-connections-optimizer-hints-and-like-escapes) | connections-and-schema |
| 132 | [Signed ids and `generates_token_for`](models-and-types.md#132-signed-ids-and-generates_token_for) | models-and-types |
| 133 | [Composite keys end to end: key order and `through` writers](associations-loading.md#133-composite-keys-end-to-end-key-order-and-through-writers) | associations-loading |
| 134 | [Default loads and default joins](querying.md#134-default-loads-and-default-joins) | querying |
| 135 | [Partial records, a common table or a select read as the model's table, loaded `pluck`](associations-loading.md#135-partial-records-a-common-table-or-a-select-read-as-the-models-table-loaded-pluck) | associations-loading |
| 136 | [Eager loading and preload statement shape](associations-loading.md#136-eager-loading-and-preload-statement-shape) | associations-loading |
| 137 | [Decimal transients, `find` messages, validating children in a context](callbacks-and-validations.md#137-decimal-transients-find-messages-validating-children-in-a-context) | callbacks-and-validations |
| 138 | [Migration files on disk: `from_dir` and `copy_migrations`](connections-and-schema.md#138-migration-files-on-disk-from_dir-and-copy_migrations) | connections-and-schema |
| 139 | [`query_constraints`, and a composite key with a NULL component](models-and-types.md#139-query_constraints-and-a-composite-key-with-a-null-component) | models-and-types |
| 140 | [Association writers over a held target](associations-loading.md#140-association-writers-over-a-held-target) | associations-loading |
| 141 | [Attribute predicates and `composed_of` assignment](models-and-types.md#141-attribute-predicates-and-composed_of-assignment) | models-and-types |
| 142 | [Cache keys, `to_param` and secure passwords](models-and-types.md#142-cache-keys-to_param-and-secure-passwords) | models-and-types |
| 143 | [Serialized documents: `serialize :content, type: Hash`](models-and-types.md#143-serialized-documents-serialize-content-type-hash) | models-and-types |
| 144 | [Write SQL, touches and the remaining STI rows](writes.md#144-write-sql-touches-and-the-remaining-sti-rows) | writes |
| 145 | [Reading a graph before it is saved](associations-loading.md#145-reading-a-graph-before-it-is-saved) | associations-loading |
| 146 | [Precision and the attributes API](models-and-types.md#146-precision-and-the-attributes-api) | models-and-types |
| 147 | [`dependent = restrict_with_error`](associations-loading.md#147-dependent--restrict_with_error) | associations-loading |
| 148 | [A scope on one link of a `through`](associations-loading.md#148-a-scope-on-one-link-of-a-through) | associations-loading |
| 149 | [Updating each row of a query through its callbacks](callbacks-and-validations.md#149-updating-each-row-of-a-query-through-its-callbacks) | callbacks-and-validations |
| 150 | [Drafts from a record and table-name settings](writes.md#150-drafts-from-a-record-and-table-name-settings) | writes |
| 151 | [Trimming a model's JSON (serializable_hash)](models-and-types.md#151-trimming-a-models-json-serializable_hash) | models-and-types |
| 152 | [Nested entries as targets, and their add callbacks](callbacks-and-validations.md#152-nested-entries-as-targets-and-their-add-callbacks) | callbacks-and-validations |
| 153 | [Statement names, cache events and the SQL log](connections-and-schema.md#153-statement-names-cache-events-and-the-sql-log) | connections-and-schema |
| 154 | [Unsaved records, translated names, and `belongs_to default:`](associations-loading.md#154-unsaved-records-translated-names-and-belongs_to-default) | associations-loading |
| 155 | [Protected environments](connections-and-schema.md#155-protected-environments) | connections-and-schema |
| 156 | [A morph over a string id column (`id_text`)](associations-loading.md#156-a-morph-over-a-string-id-column-id_text) | associations-loading |
| 157 | [Preloading over rows that already carry the relation (`Row`)](associations-loading.md#157-preloading-over-rows-that-already-carry-the-relation-row) | associations-loading |
| 158 | [Nested attributes through `create_with` (`Query::create_with_nested`)](associations-loading.md#158-nested-attributes-through-create_with-querycreate_with_nested) | associations-loading |
| 159 | [Reading a built row (`Built::read`)](associations-loading.md#159-reading-a-built-row-builtread) | associations-loading |
| 160 | [Association callbacks on built records, and `after_initialize` with the key](callbacks-and-validations.md#160-association-callbacks-on-built-records-and-after_initialize-with-the-key) | callbacks-and-validations |
| 161 | [Naming the second visit of an eager-loaded table (`reads_alias`)](associations-loading.md#161-naming-the-second-visit-of-an-eager-loaded-table-reads_alias) | associations-loading |
| 162 | [A polymorphic reference's changes](associations-loading.md#162-a-polymorphic-references-changes) | associations-loading |
| 163 | [Through relations: a link-table filter and `inverse_of`](associations-loading.md#163-through-relations-a-link-table-filter-and-inverse_of) | associations-loading |
| 164 | [Reporting `build` of a deprecated association (`build_on`)](associations-loading.md#164-reporting-build-of-a-deprecated-association-build_on) | associations-loading |
| 165 | [`alias_attribute`, `has_attribute` and a table alias for `from`](models-and-types.md#165-alias_attribute-has_attribute-and-a-table-alias-for-from) | models-and-types |
| 166 | [Date parts, `extract`](querying.md#166-date-parts-extract) | querying |
| 167 | [`CUBE`, `ROLLUP` and `GROUPING SETS`](querying.md#167-cube-rollup-and-grouping-sets) | querying |
| 168 | [An extra value beside each record, with `eager_load`](associations-loading.md#168-an-extra-value-beside-each-record-with-eager_load) | associations-loading |
| 169 | [A scope that narrows the select list, `reselect` and `merge_select`](querying.md#169-a-scope-that-narrows-the-select-list-reselect-and-merge_select) | querying |
| 170 | [Lateral joins, `join_lateral`](querying.md#170-lateral-joins-join_lateral) | querying |
| 171 | [Named windows](querying.md#171-named-windows) | querying |
| 172 | [Refusing writes, `preventing_writes()`](connections-and-schema.md#172-refusing-writes-preventing_writes) | connections-and-schema |
| 173 | [Connection URLs as values, `DatabaseUrl`](connections-and-schema.md#173-connection-urls-as-values-databaseurl) | connections-and-schema |
| 174 | [Pool keys as values, `PoolSettings`](connections-and-schema.md#174-pool-keys-as-values-poolsettings) | connections-and-schema |
| 175 | [Case arms, grouping elements, row comparison and the rest of the expression kit](querying.md#175-case-arms-grouping-elements-row-comparison-and-the-rest-of-the-expression-kit) | querying |
| 176 | [Reference: batches, loaded rows, aliased joins and query flags](associations-loading.md#176-reference-batches-loaded-rows-aliased-joins-and-query-flags) | associations-loading |
| 177 | [The date of a timestamp, `date`](querying.md#177-the-date-of-a-timestamp-date) | querying |
| 178 | [A bulk expression update without the `updated_at` stamp](writes.md#178-a-bulk-expression-update-without-the-updated_at-stamp) | writes |
| 179 | [Left join a subquery, read its column without `Option`](querying.md#179-left-join-a-subquery-read-its-column-without-option) | querying |
| 180 | [Cast to a decimal](querying.md#180-cast-to-a-decimal) | querying |
| 182 | [hstore arrays, citext and bit strings](pg-types.md#182-hstore-arrays-citext-and-bit-strings) | pg-types |
| 183 | [Pool counters, flush, prepopulate and keepalive](connections-and-schema.md#183-pool-counters-flush-prepopulate-and-keepalive) | connections-and-schema |
| 185 | [Geometric and network values, text forms and arrays](pg-types.md#185-geometric-and-network-values-text-forms-and-arrays) | pg-types |
| 186 | [Bit strings: text forms and the dump](pg-types.md#186-bit-strings-text-forms-and-the-dump) | pg-types |
| 187 | [A table with an optimizer hint, `from_raw`](connections-and-schema.md#187-a-table-with-an-optimizer-hint-from_raw) | connections-and-schema |
| 188 | [Days between two dates, `days_between`](querying.md#188-days-between-two-dates-days_between) | querying |
| 189 | [Trees, `descendants_of` and `ancestors_of`](querying.md#189-trees-descendants_of-and-ancestors_of) | querying |
| 190 | [Blank-padded `char` columns, `char = N`](querying.md#190-blank-padded-char-columns-char--n) | querying |
| 191 | [A deadlock victim retried, `TxOptions::retry`](connections-and-schema.md#191-a-deadlock-victim-retried-txoptionsretry) | connections-and-schema |
| 192 | [Generated columns, `#[column(generated)]`](connections-and-schema.md#192-generated-columns-columngenerated) | connections-and-schema |
| 193 | [Collation inside a query, `sql::collate`](connections-and-schema.md#193-collation-inside-a-query-sqlcollate) | connections-and-schema |
| 195 | [SQLite connection options: directories, `database_exists`, shared cache](connections-and-schema.md#195-sqlite-connection-options-directories-database_exists-shared-cache) | connections-and-schema |
| 196 | [Filtered binds in the SQL log](connections-and-schema.md#196-filtered-binds-in-the-sql-log) | connections-and-schema |
| 197 | [Preloading a scope that reads the owner](associations-loading.md#197-preloading-a-scope-that-reads-the-owner) | associations-loading |
| 198 | [`Isolation::ReadUncommitted` on SQLite](connections-and-schema.md#198-isolationreaduncommitted-on-sqlite) | connections-and-schema |
| 199 | [Range functions and set operators](pg-types.md#199-range-functions-and-set-operators) | pg-types |
| 200 | [Connection and driver settings](connections-and-schema.md#200-connection-and-driver-settings) | connections-and-schema |
| 201 | [PostgreSQL value types](pg-types.md#201-postgresql-value-types) | pg-types |
| 202 | [Structure dump, load and purge](connections-and-schema.md#202-structure-dump-load-and-purge) | connections-and-schema |
| 203 | [SQLite connection config](connections-and-schema.md#203-sqlite-connection-config) | connections-and-schema |
| 204 | [Truncate a timestamp](connections-and-schema.md#204-truncate-a-timestamp) | connections-and-schema |
| 205 | [Read a JSON key](pg-types.md#205-read-a-json-key) | pg-types |
| 206 | [PostgreSQL intervals](pg-types.md#206-postgresql-intervals) | pg-types |
| 207 | [Schema-qualified enum types](pg-types.md#207-schema-qualified-enum-types) | pg-types |
| 208 | [Set a column from a subquery](writes.md#208-set-a-column-from-a-subquery) | writes |
| 209 | [Generate a day series with a recursive CTE](querying.md#209-generate-a-day-series-with-a-recursive-cte) | querying |
| 210 | [Infinity and BC dates](pg-types.md#210-infinity-and-bc-dates) | pg-types |
| 211 | [Money sums and defaults](pg-types.md#211-money-sums-and-defaults) | pg-types |
| 212 | [Serial and identity columns](pg-types.md#212-serial-and-identity-columns) | pg-types |
| 213 | [Database tasks, create and drop](connections-and-schema.md#213-database-tasks-create-and-drop) | connections-and-schema |
| 214 | [Generated columns, stored and virtual](connections-and-schema.md#214-generated-columns-stored-and-virtual) | connections-and-schema |
| 215 | [hstore keys and edits](pg-types.md#215-hstore-keys-and-edits) | pg-types |
| 216 | [`strict_strings`: SQLite without double-quoted string literals](connections-and-schema.md#216-strict_strings-sqlite-without-double-quoted-string-literals) | connections-and-schema |
| 217 | [PostgreSQL extensions](pg-types.md#217-postgresql-extensions) | pg-types |
| 218 | [PostgreSQL foreign tables](pg-types.md#218-postgresql-foreign-tables) | pg-types |
| 219 | [PostgreSQL enum type DDL](pg-types.md#219-postgresql-enum-type-ddl) | pg-types |
| 220 | [Collections of an unsaved owner](associations-loading.md#220-collections-of-an-unsaved-owner) | associations-loading |
| 221 | [Geometric operators, NULLs and reflecting PostgreSQL types](pg-types.md#221-geometric-operators-nulls-and-reflecting-postgresql-types) | pg-types |
| 222 | [A JSON column that may hold invalid text, `LenientJson`](pg-types.md#222-a-json-column-that-may-hold-invalid-text-lenientjson) | pg-types |
| 224 | [`ltree` columns and collation in the schema dump](pg-types.md#224-ltree-columns-and-collation-in-the-schema-dump) | pg-types |
| 225 | [Encrypted attributes: the model-level API](encryption.md#225-encrypted-attributes-the-model-level-api) | encryption |
| 226 | [Typed JSON reads, trimming, pinned values, raw conditions](pg-types.md#226-typed-json-reads-trimming-pinned-values-raw-conditions) | pg-types |
| 227 | [Aliased correlated subqueries, hstore edits, portable raw text](pg-types.md#227-aliased-correlated-subqueries-hstore-edits-portable-raw-text) | pg-types |
| 228 | [Full-text documents and advisory locks](pg-types.md#228-full-text-documents-and-advisory-locks) | pg-types |
| 229 | [Encrypted attributes that ignore case](encryption.md#229-encrypted-attributes-that-ignore-case) | encryption |
| 230 | [Encryption row tests: messages, properties, serializer, unencrypted data](encryption.md#230-encryption-row-tests-messages-properties-serializer-unencrypted-data) | encryption |
| 231 | [Names added by other units, as the guide now states them](encryption.md#231-names-added-by-other-units-as-the-guide-now-states-them) | encryption |
| 232 | [Ordering groups, and the model-level shortcuts](querying.md#232-ordering-groups-and-the-model-level-shortcuts) | querying |
| 233 | [Date arithmetic](querying.md#233-date-arithmetic) | querying |
| 234 | [Rounding a `Decimal`](querying.md#234-rounding-a-decimal) | querying |
| 235 | [Joining back to the table you started from](querying.md#235-joining-back-to-the-table-you-started-from) | querying |
| 236 | [A JSON array column, `Vec<Json<T>>`](pg-types.md#236-a-json-array-column-vecjsont) | pg-types |
| 237 | [Portable date parts, SQLite extract](connections-and-schema.md#237-portable-date-parts-sqlite-extract) | connections-and-schema |
| 300 | [Relation-chain differential generator](differential-tests.md#300-relation-chain-differential-generator) | differential-tests |
| 301 | [Bulk-write differential generator](differential-tests.md#301-bulk-write-differential-generator) | differential-tests |
| 302 | [Schema-migration differential generator](differential-tests.md#302-schema-migration-differential-generator) | differential-tests |
| 303 | [Data steps in migrations: `run` and `run_with_down`](connections-and-schema.md#303-data-steps-in-migrations-run-and-run_with_down) | connections-and-schema |
| 304 | [Database tasks: typed `CREATE DATABASE`, task messages, SQLite root, forced purge](connections-and-schema.md#304-database-tasks-typed-create-database-task-messages-sqlite-root-forced-purge) | connections-and-schema |
| 305 | [Schema-qualified models with quoted parts](connections-and-schema.md#305-schema-qualified-models-with-quoted-parts) | connections-and-schema |
| 306 | [Corpus app `newsdesk`: multi-schema, collation, generated columns, error classes](differential-tests.md#306-corpus-app-newsdesk-multi-schema-collation-generated-columns-error-classes) | differential-tests |
| 307 | [Concurrency stress on PostgreSQL](differential-tests.md#307-concurrency-stress-on-postgresql) | differential-tests |
| 308 | [Roles and shards](connections-and-schema.md#308-roles-and-shards) | connections-and-schema |
| 309 | [Structure dump: schema selection and per-driver flags](connections-and-schema.md#309-structure-dump-schema-selection-and-per-driver-flags) | connections-and-schema |
| 311 | [Encryption rows, protected mode and custom codecs](encryption.md#311-encryption-rows-protected-mode-and-custom-codecs) | encryption |
| 312 | [Encrypted attributes by name, listeners and dump/load](encryption.md#312-encrypted-attributes-by-name-listeners-and-dumpload) | encryption |
| 313 | [Looking up legacy plaintext on a downcasing scheme](encryption.md#313-looking-up-legacy-plaintext-on-a-downcasing-scheme) | encryption |
| 314 | [The encryption plumbing: byte codecs, scopes in sync code, key providers](encryption.md#314-the-encryption-plumbing-byte-codecs-scopes-in-sync-code-key-providers) | encryption |
| 320 | [Listings: ranges, exclusion constraints, geometry and saved searches](pg-types.md#320-listings-ranges-exclusion-constraints-geometry-and-saved-searches) | pg-types |
| 321 | [Full-text extras: tsquery columns and operators](pg-types.md#321-full-text-extras-tsquery-columns-and-operators) | pg-types |
| 322 | [Network addresses: `inet`, `cidr`, `macaddr`](pg-types.md#322-network-addresses-inet-cidr-macaddr) | pg-types |
| 323 | [Interval arithmetic](pg-types.md#323-interval-arithmetic) | pg-types |
| 324 | [Money arithmetic](pg-types.md#324-money-arithmetic) | pg-types |
| 325 | [Bit-string operators](pg-types.md#325-bit-string-operators) | pg-types |
| 326 | [Geometry functions and relations](pg-types.md#326-geometry-functions-and-relations) | pg-types |
| 327 | [xml queries](pg-types.md#327-xml-queries) | pg-types |
| 328 | [Multiranges](pg-types.md#328-multiranges) | pg-types |
| 329 | [Range arrays and range value fidelity](pg-types.md#329-range-arrays-and-range-value-fidelity) | pg-types |
| 330 | [A row stream over a driver cursor, `stream(db)`](querying.md#330-a-row-stream-over-a-driver-cursor-streamdb) | querying |
| 331 | [Row locks and optimistic locking across contexts](differential-tests.md#331-row-locks-and-optimistic-locking-across-contexts) | differential-tests |
| 332 | [Nested, filtered and counted preloads across contexts](differential-tests.md#332-nested-filtered-and-counted-preloads-across-contexts) | differential-tests |
| 333 | [Migrations and the runner across contexts](differential-tests.md#333-migrations-and-the-runner-across-contexts) | differential-tests |
| 334 | [Filters, ordering and paging across contexts](differential-tests.md#334-filters-ordering-and-paging-across-contexts) | differential-tests |
| 335 | [Column types across contexts](differential-tests.md#335-column-types-across-contexts) | differential-tests |
| 336 | [Joins across contexts](differential-tests.md#336-joins-across-contexts) | differential-tests |
| 337 | [Validations and write helpers across contexts](differential-tests.md#337-validations-and-write-helpers-across-contexts) | differential-tests |
| 338 | [CTEs, set operations, windows and bulk writes across contexts](differential-tests.md#338-ctes-set-operations-windows-and-bulk-writes-across-contexts) | differential-tests |
| 339 | [Soft delete and write hooks across contexts](differential-tests.md#339-soft-delete-and-write-hooks-across-contexts) | differential-tests |
| 350 | [Composite `through`: `dependent = nullify` and a singular `set`](associations-loading.md#350-composite-through-dependent--nullify-and-a-singular-set) | associations-loading |
| 352 | [`limit_per_parent`: the first `n` rows of each parent in one preload](associations-loading.md#352-limit_per_parent-the-first-n-rows-of-each-parent-in-one-preload) | associations-loading |
| 353 | [`strict_loading`: rows that refuse a lazy association query](associations-loading.md#353-strict_loading-rows-that-refuse-a-lazy-association-query) | associations-loading |
| 354 | [Named rows: `#[derive(Row)]` for raw SQL and `#[projection]` with `select_as`](models-and-types.md#354-named-rows-deriverow-for-raw-sql-and-projection-with-select_as) | models-and-types |
| 355 | [A `default_scope` that joins, and joining to a scoped model](querying.md#355-a-default_scope-that-joins-and-joining-to-a-scoped-model) | querying |
| 356 | [`default_eager_load`: the association comes from the scope's own join](associations-loading.md#356-default_eager_load-the-association-comes-from-the-scopes-own-join) | associations-loading |
| 357 | [`count_for`, a filtered `with_count` and a nested `with_count`](associations-loading.md#357-count_for-a-filtered-with_count-and-a-nested-with_count) | associations-loading |
| 358 | [`strict_loading!(mode: :n_plus_one_only)`, and the mark reaching nested includes](associations-loading.md#358-strict_loadingmode-n_plus_one_only-and-the-mark-reaching-nested-includes) | associations-loading |
| 370 | [Typed `CREATE DATABASE` options](connections-and-schema.md#370-typed-create-database-options) | connections-and-schema |
| 400 | [Typed full-text search](pg-types.md#400-typed-full-text-search) | pg-types |
| 401 | [Event-sourced projections: windows, causation chains, buckets](querying.md#401-event-sourced-projections-windows-causation-chains-buckets) | querying |
| 402 | [Money: Decimal columns, rounding modes, FX tables](pg-types.md#402-money-decimal-columns-rounding-modes-fx-tables) | pg-types |
| 410 | [Row-value ordering, the keyset predicate](querying.md#410-row-value-ordering-the-keyset-predicate) | querying |
| 411 | [Numeric promotion: decimal × integer, and integers of different widths](querying.md#411-numeric-promotion-decimal--integer-and-integers-of-different-widths) | querying |
| 412 | [The three limits closed: integer × decimal, `eq`/`ne` across widths, decimal against `f64`](querying.md#412-the-three-limits-closed-integer--decimal-eqne-across-widths-decimal-against-f64) | querying |
| 413 | [Mixed integer widths in arithmetic, decimal and `f64` literals](querying.md#413-mixed-integer-widths-in-arithmetic-decimal-and-f64-literals) | querying |
| 414 | [Typed operator traits in the prelude](pg-types.md#414-typed-operator-traits-in-the-prelude) | pg-types |
| 420 | [`unscope(:group)` on a grouped query, and a relation scope that groups](associations-loading.md#420-unscopegroup-on-a-grouped-query-and-a-relation-scope-that-groups) | associations-loading |
| 421 | [A scoped link read twice by a `through` chain](associations-loading.md#421-a-scoped-link-read-twice-by-a-through-chain) | associations-loading |
| 422 | [`hstore` columns: stores, arrays and store accessors](pg-types.md#422-hstore-columns-stores-arrays-and-store-accessors) | pg-types |
| 423 | [Geometric columns read as Rails reads them](pg-types.md#423-geometric-columns-read-as-rails-reads-them) | pg-types |
| 424 | [Hstore values cast, serialize and take a coder](pg-types.md#424-hstore-values-cast-serialize-and-take-a-coder) | pg-types |
| 425 | [Range columns read and write as Rails' do](pg-types.md#425-range-columns-read-and-write-as-rails-do) | pg-types |
| 426 | [`#[cte]`: a common table as a type](querying.md#426-cte-a-common-table-as-a-type) | querying |
| 427 | [A counter cache over a composite foreign key](associations-loading.md#427-a-counter-cache-over-a-composite-foreign-key) | associations-loading |
| 428 | [Range text and time zones](pg-types.md#428-range-text-and-time-zones) | pg-types |
| 430 | [Raw statements: an empty read keeps its columns, `exec_query`, `insert`](querying.md#430-raw-statements-an-empty-read-keeps-its-columns-exec_query-insert) | querying |
| 431 | [Lenient `UuidAttr` and `ArrayAttr<T>` casts](models-and-types.md#431-lenient-uuidattr-and-arrayattrt-casts) | models-and-types |
| 432 | [`quoting`: `quote`, `quote_string`, `type_cast`, the wide-integer guard](models-and-types.md#432-quoting-quote-quote_string-type_cast-the-wide-integer-guard) | models-and-types |
| 433 | [Timestamp, datetime and decimal arrays](pg-types.md#433-timestamp-datetime-and-decimal-arrays) | pg-types |
| 434 | [Arrays with NULL elements](pg-types.md#434-arrays-with-null-elements) | pg-types |
| 435 | [Two-dimensional arrays](pg-types.md#435-two-dimensional-arrays) | pg-types |
| 436 | [Native PostgreSQL enums](pg-types.md#436-native-postgresql-enums) | pg-types |
| 437 | [`columns_for_distinct`](querying.md#437-columns_for_distinct) | querying |
| 438 | [`distinct_on`](querying.md#438-distinct_on) | querying |
| 439 | [`allow_retry` on statement events](connections-and-schema.md#439-allow_retry-on-statement-events) | connections-and-schema |
| 450 | [A record that is not stored yet](writes.md#450-a-record-that-is-not-stored-yet) | writes |
| 451 | [Connection URL corners](connections-and-schema.md#451-connection-url-corners) | connections-and-schema |
| 452 | [Structure dump and load](connections-and-schema.md#452-structure-dump-and-load) | connections-and-schema |
| 453 | [A JSON, CTE, window and bulk-write workout](differential-tests.md#453-a-json-cte-window-and-bulk-write-workout) | differential-tests |
| 454 | [STI, encrypted columns, counters and callbacks together](encryption.md#454-sti-encrypted-columns-counters-and-callbacks-together) | encryption |
| 455 | [Named types you meet in signatures](models-and-types.md#455-named-types-you-meet-in-signatures) | models-and-types |
| 456 | [The other PostgreSQL operator traits](pg-types.md#456-the-other-postgresql-operator-traits) | pg-types |
| 460 | [Things that look wrong and are not: examples that compile](basics.md#460-things-that-look-wrong-and-are-not-examples-that-compile) | basics |
| 480 | [Nested `while_preventing_writes(false)`](connections-and-schema.md#480-nested-while_preventing_writesfalse) | connections-and-schema |
| 481 | [Pool preconnect and max_age jitter](connections-and-schema.md#481-pool-preconnect-and-max_age-jitter) | connections-and-schema |
| 482 | [connected_to(role)](connections-and-schema.md#482-connected_torole) | connections-and-schema |
| 483 | [Per-role pool sizes](connections-and-schema.md#483-per-role-pool-sizes) | connections-and-schema |
| 490 | [Locale switching for validation and error messages](connections-and-schema.md#490-locale-switching-for-validation-and-error-messages) | connections-and-schema |
| 500 | [Adapter odds and ends](connections-and-schema.md#500-adapter-odds-and-ends) | connections-and-schema |
| 501 | [Infinity strings](pg-types.md#501-infinity-strings) | pg-types |
| 502 | [Money casts, network dirty tracking](pg-types.md#502-money-casts-network-dirty-tracking) | pg-types |
| 503 | [PostgreSQL index operator classes](pg-types.md#503-postgresql-index-operator-classes) | pg-types |
| 510 | [DISTINCT with ORDER BY on another column](querying.md#510-distinct-with-order-by-on-another-column) | querying |
| 511 | [Truncating tables](connections-and-schema.md#511-truncating-tables) | connections-and-schema |
| 512 | [Editing an array column](pg-types.md#512-editing-an-array-column) | pg-types |
| 513 | [Times with an offset](querying.md#513-times-with-an-offset) | querying |
| 515 | [`tsvector` and domain columns](pg-types.md#515-tsvector-and-domain-columns) | pg-types |
| 516 | [SQLite connection settings](connections-and-schema.md#516-sqlite-connection-settings) | connections-and-schema |
| 517 | [Building a small tracker: the pieces a Rails developer reaches for first](pg-types.md#517-building-a-small-tracker-the-pieces-a-rails-developer-reaches-for-first) | pg-types |
| 519 | [Reflection round trip](connections-and-schema.md#519-reflection-round-trip) | connections-and-schema |
| 520 | [Numericality options and the order of validation errors](callbacks-and-validations.md#520-numericality-options-and-the-order-of-validation-errors) | callbacks-and-validations |
| 521 | [Another stored text for a variant: `#[also("..")]`](models-and-types.md#521-another-stored-text-for-a-variant-also) | models-and-types |
| 522 | [Lossy plaintext, SQLite pragma values](encryption.md#522-lossy-plaintext-sqlite-pragma-values) | encryption |
| 523 | [A ledger of text versions](connections-and-schema.md#523-a-ledger-of-text-versions) | connections-and-schema |
| 524 | [Association corpus findings: guild, estate, archive](associations-loading.md#524-association-corpus-findings-guild-estate-archive) | associations-loading |
| 525 | [Time-zone-aware attributes](models-and-types.md#525-time-zone-aware-attributes) | models-and-types |
| 526 | [The column cache: `columns_hash`, `reset_column_information`, dump](connections-and-schema.md#526-the-column-cache-columns_hash-reset_column_information-dump) | connections-and-schema |
| 527 | [Association extensions through the proxy, `size` of any collection](associations-loading.md#527-association-extensions-through-the-proxy-size-of-any-collection) | associations-loading |
| 528 | [Query-log tags on COMMIT and ROLLBACK](connections-and-schema.md#528-query-log-tags-on-commit-and-rollback) | connections-and-schema |
| 529 | [update_attribute, toggle!, increment!](writes.md#529-update_attribute-toggle-increment) | writes |
| 530 | [Blank secure tokens](models-and-types.md#530-blank-secure-tokens) | models-and-types |
| 531 | [`serial`, `ltree`, and a schema in an index name](migrations.md#531-serial-ltree-and-a-schema-in-an-index-name) | migrations |
| 532 | [Roles: `Routed::transaction` and `DatabaseSelector`](connections-and-schema.md#532-roles-routedtransaction-and-databaseselector) | connections-and-schema |
| 533 | [Callback order, `prepend`, and halting](callbacks-and-validations.md#533-callback-order-prepend-and-halting) | callbacks-and-validations |
| 534 | [`store` over a text column and a NULL `serialize`](models-and-types.md#534-store-over-a-text-column-and-a-null-serialize) | models-and-types |
| 535 | [Numericality order, `in_range`, and `when` / `unless` on a field](callbacks-and-validations.md#535-numericality-order-in_range-and-when--unless-on-a-field) | callbacks-and-validations |
| 536 | [`default_timezone`: local wall time](connections-and-schema.md#536-default_timezone-local-wall-time) | connections-and-schema |



| 538 | [Constraint names are Rails'](migrations.md#538-constraint-names-are-rails) | migrations |
| 537 | [`normalizes` with `apply_to_nil`](writes.md#537-normalizes-with-apply_to_nil) | writes |

| 540 | [Function and sequence defaults: `default_function`](models-and-types.md#540-function-and-sequence-defaults-default_function) | models-and-types |

| 541 | [`references` types and `change_column` nullability](migrations.md#541-references-types-and-change_column-nullability) | migrations |
| 539 | [`dependent = delete` on a polymorphic reference](associations-loading.md#539-dependent--delete-on-a-polymorphic-reference) | associations-loading |

| 542 | [Saved changes, inherited and skipped callbacks, destroy order](callbacks-and-validations.md#542-saved-changes-inherited-and-skipped-callbacks-destroy-order) | callbacks-and-validations |
| 543 | [`decimal(p, s)` rounds on assignment](models-and-types.md#543-decimalp-s-rounds-on-assignment) | models-and-types |
| 544 | [Rollback callbacks run once per row](callbacks-and-validations.md#544-rollback-callbacks-run-once-per-row) | callbacks-and-validations |
| 545 | [The password reset token](models-and-types.md#545-the-password-reset-token) | models-and-types |
| 550 | [Polymorphic `has_many` on a single-table-inheritance subtype](associations-loading.md#550-polymorphic-has_many-on-a-single-table-inheritance-subtype) | associations-loading |
| 546 | [Callback order that follows declaration order](callbacks-and-validations.md#546-callback-order-that-follows-declaration-order) | callbacks-and-validations |
| 547 | [`create_or_find_by` and a failed validation](writes.md#547-create_or_find_by-and-a-failed-validation) | writes |
| 548 | [Partial records: the key, `read`, `present`, and Rails' message](querying.md#548-partial-records-the-key-read-present-and-rails-message) | querying |
| 549 | [`has_many :through` writes and `source_type` as Rails](associations-loading.md#549-has_many-through-writes-and-source_type-as-rails) | associations-loading |

| 551 | [Message catalogs: formats, `%{value}`, `%{model}`, scopes and plural names](callbacks-and-validations.md#551-message-catalogs-formats-value-model-scopes-and-plural-names) | callbacks-and-validations |

| 552 | [Booleans in DDL, and comments on SQLite](migrations.md#552-booleans-in-ddl-and-comments-on-sqlite) | migrations |

| 553 | [Commit callback order: `run_after_transaction_callbacks_in_order_defined`](callbacks-and-validations.md#553-commit-callback-order-run_after_transaction_callbacks_in_order_defined) | callbacks-and-validations |
| 554 | [A text enum whose key is not its stored text: `#[label]`](models-and-types.md#554-a-text-enum-whose-key-is-not-its-stored-text-label) | models-and-types |

| 555 | [Promises chained with `then`](querying.md#555-promises-chained-with-then) | querying |
| 565 | [A partial unique index as the upsert target, and a given `created_at`](writes.md#565-a-partial-unique-index-as-the-upsert-target-and-a-given-created_at) | writes |
| 556 | [`reload` keeps strict loading](associations-loading.md#556-reload-keeps-strict-loading) | associations-loading |
| 557 | [`clear_changes()`: Rails' `clear_changes_information`](writes.md#557-clear_changes-rails-clear_changes_information) | writes |
| 558 | [A store that clears to NULL: `AsText<Serialized<T>>`](models-and-types.md#558-a-store-that-clears-to-null-astextserializedt) | models-and-types |

| 559 | [An around callback that does not yield, and when a parent is touched](callbacks-and-validations.md#559-an-around-callback-that-does-not-yield-and-when-a-parent-is-touched) | callbacks-and-validations |
| 560 | [Turning strict loading off, and `strict_loading_mode`](associations-loading.md#560-turning-strict-loading-off-and-strict_loading_mode) | associations-loading |
| 561 | [`stored_attributes` and reading a store by key](models-and-types.md#561-stored_attributes-and-reading-a-store-by-key) | models-and-types |
| 562 | [Nested transactions and failing callbacks](writes.md#562-nested-transactions-and-failing-callbacks) | writes |
| 563 | [Grouped `offset` and calculations over joins and eager loads](querying.md#563-grouped-offset-and-calculations-over-joins-and-eager-loads) | querying |
| 564 | [`DecimalAttr`, `BooleanAttr`, `DateAttr`, `JsonAttr`: the types Rails names](models-and-types.md#564-decimalattr-booleanattr-dateattr-jsonattr-the-types-rails-names) | models-and-types |
| 566 | [A coded column writes NULL for its default](models-and-types.md#566-a-coded-column-writes-null-for-its-default) | models-and-types |

| 567 | [`counter_cache` with `touch` touches in the counter's `UPDATE`](associations-loading.md#567-counter_cache-with-touch-touches-in-the-counters-update) | associations-loading |

| 568 | [Decimals: projections take the column's scale, `numericality` takes a `Decimal`](models-and-types.md#568-decimals-projections-take-the-columns-scale-numericality-takes-a-decimal) | models-and-types |
| 569 | [A `has_one` dependent acts only on a row that exists](associations-loading.md#569-a-has_one-dependent-acts-only-on-a-row-that-exists) | associations-loading |
| 570 | [`allow_nil`, `allow_blank` and `strict` beside the rules of a field](callbacks-and-validations.md#570-allow_nil-allow_blank-and-strict-beside-the-rules-of-a-field) | callbacks-and-validations |
| 571 | [Asserting on the statements a block sends: `assert_queries_count`](fixtures.md#571-asserting-on-the-statements-a-block-sends-assert_queries_count) | fixtures |
| 580 | [Names of bulk-write statements](querying.md#580-names-of-bulk-write-statements) | querying |
| 581 | [Time zones: `Time.zone`, `TimeWithZone` and zone-aware columns](querying.md#581-time-zones-timezone-timewithzone-and-zone-aware-columns) | querying |
| 582 | [Copying a SQLite table: `copy_table`](connections-and-schema.md#582-copying-a-sqlite-table-copy_table) | connections-and-schema |
| 583 | [The model a fixture file is loaded as: `table_as`](fixtures.md#583-the-model-a-fixture-file-is-loaded-as-table_as) | fixtures |
| 584 | [`frozen_encryption` as a context property](encryption.md#584-frozen_encryption-as-a-context-property) | encryption |
| 585 | [`strict_loading = false`, the mode predicates and the violation message](associations-loading.md#585-strict_loading--false-the-mode-predicates-and-the-violation-message) | associations-loading |
| 586 | [Asking a model about its family: `sti_name`, `base_class_name`](models-and-types.md#586-asking-a-model-about-its-family-sti_name-base_class_name) | models-and-types |
| 587 | [`references` and `eager_loading?`: a `includes(..)` that the query names becomes a join](associations-loading.md#587-references-and-eager_loading-a-includes-that-the-query-names-becomes-a-join) | associations-loading |
| 588 | [Raw SQL text in order, joins and `from`](associations-loading.md#588-raw-sql-text-in-order-joins-and-from) | associations-loading |
| 589 | [`unprepared_statement`: one scope without prepared statements](connections-and-schema.md#589-unprepared_statement-one-scope-without-prepared-statements) | connections-and-schema |
| 590 | [A held connection verifies itself before a statement it cannot retry](connections-and-schema.md#590-a-held-connection-verifies-itself-before-a-statement-it-cannot-retry) | connections-and-schema |
| 591 | [Reference: the remaining public names](models-and-types.md#591-reference-the-remaining-public-names) | models-and-types |
| 592 | [Reference: the remaining public names](encryption.md#592-reference-the-remaining-public-names) | encryption |
| 593 | [Reference: the remaining public names](connections-and-schema.md#593-reference-the-remaining-public-names) | connections-and-schema |
| 594 | [Reference: the remaining public names](callbacks-and-validations.md#594-reference-the-remaining-public-names) | callbacks-and-validations |
| 595 | [Reference: the remaining public names](querying.md#595-reference-the-remaining-public-names) | querying |
| 596 | [Reference: the remaining public names](fixtures.md#596-reference-the-remaining-public-names) | fixtures |
| 597 | [Reference: the remaining public names](associations-loading.md#597-reference-the-remaining-public-names) | associations-loading |
| 598 | [Reference: the remaining public names](migrations.md#598-reference-the-remaining-public-names) | migrations |
| 599 | [Reference: the remaining public names](writes.md#599-reference-the-remaining-public-names) | writes |
| 600 | [What a column can hold](models-and-types.md#600-what-a-column-can-hold) | models-and-types |
| 601 | [A migration under a running app](connections-and-schema.md#601-a-migration-under-a-running-app) | connections-and-schema |
