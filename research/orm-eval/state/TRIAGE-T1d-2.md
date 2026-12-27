# T1d batch 2 triage (D61)

529 rows re-triaged across 22 files. Old: R18 242, R10 106, R01 101, R13 26, R11 23, R14 11, R05 10, R06 5, R17 4, R08 1.

New: port 62, compile-fail 7, na(R17) 1, deferred 459.

Deferred slugs: autosave 147, association-writers 47, strict-loading 46, schema-reflection 41, association-reflection 35, callback-chain 23, schema-dump 16, composed-of 14, association-callbacks 12, sti 10, create-with 9, query-cache 9, default-scope 6, i18n-messages 6, instrumentation 6, async-load 4, database-tasks 4, habtm 4, nested-attributes 4, validation-contexts 3, attribute-aliases 3, polymorphic 2, query-constraints 2, reset-counters 2, inverse-of 1, query-annotation 1, relation-extending 1, virtual-attributes 1.

New slugs: association-writers (has_one/has_one-through assign, build, create with implicit save), association-reflection (reflect_on_association, klass, foreign_key), composed-of (value-object aggregates), attribute-aliases (alias_attribute), query-constraints (composite query_constraints), query-annotation (annotate), virtual-attributes (attribute not backed by a column).

Doubtful: reflection klass-not-found / name-error rows set to compile-fail (7); has_one_through "assigning" rows put under association-writers; "loaded relation" R01 rows set to port on the assumption that an explicit Vec is the loaded state; counter_cache in-memory update rows set to port; absence_validation test_does_not_call_to_a_on_associations set to autosave; finder test_exists_with_strong_parameters set to na(R17); insert_all index-lookup row set to schema-reflection; migrator verbosity set to database-tasks.
