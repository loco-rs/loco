# T1d batch 1 re-triage (D61)

529 rows moved off na(R01|R05|R06|R08|R10|R11|R13|R14|R17|R18). Old: R01 115, R18 77, R05 29, R10 34, R06 91, R11 33, R13 113, R08 4, R17 19, R14 14.

New status counts: port 83, compile-fail 3, na(R17) 2, deferred 441:
collection-proxy 80, default-scope 76, query-cache 59, sti 33, instrumentation 22, schema-reflection 21, unscope 16, inverse-of 14, preload-available-records 13, unique-validation-index 13, i18n-messages 12, delegated-type 12, in-batches-relation 11, autosave 10, create-with 8, virtual-attributes 7, deprecated-associations 6, schema-dump 6, query-annotations 5, alias-attribute 4, explain 3, dirty-tracking 2, primary-key-prefix 2, transaction-callbacks 2, validation-contexts 1, async-load 1, nested-attributes 1, association-callbacks 1.

Every changed row: decision = "D61", tag `was:na(Rnn)`. The two na(R17) rows also carry an `r17:` reason.

## New slugs
- collection-proxy: has_many proxy with an in-memory target (build/new/<</replace/ids=, unsaved owner, dirty target).
- preload-available-records: Preloader `available_records` / already-loaded reuse.
- unique-validation-index: uniqueness validation query-count behaviour with a unique index.
- virtual-attributes, alias-attribute, primary-key-prefix, query-annotations, deprecated-associations.

## Doubtful rows
- R01 judged port in bulk (explicit load): "no query fired if loaded" tests assert query counts and may be better as instrumentation-dependent.
- primary_keys `create_without_primary_key_no_extra_query`, active_record_schema `normalize_version` (schema-reflection, weak fit).
- result_test (5 rows, port): `cast_values`/`column_types` assume Result type metadata; check against SPEC §4.12 Row.
- has_many `association_keys_bypass_attribute_protection` etc. put under collection-proxy.
- na(R17): `anonymous_has_many`, `where_with_strong_parameters`.
- compile-fail: `deleting_by_string_id`, `deleting_self_type_mismatch`, `exceptions_have_suggestions_for_fix` (string association name).
- R08 rows (3 port): dependence/transaction rollback rely on Atomic bound (SPEC 6.6).
