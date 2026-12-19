# T1d batch 3 triage (D61)

529 rows changed in 23 files; every changed row has `decision = "D61"` and a `was:na(Rnn)` tag. `manifest.py lint` passes.

Old: R18 183, R13 106, R10 88, R14 58, R06 56, R01 22, R05 8, R11 8.
New: deferred 472, port 49, na(R17) 6, na(R15) 1, na(R03) 1.

## Slugs (deferred count)
nested-attributes 109, schema-dump 65, async-load 48, scoping 37*, autosave 28, query-logs 25*, token-for 18*, association-deprecation 21*, instrumentation 14, default-scope 12, dirty-tracking 12, schema-reflection 11, migration-copy 11*, create-with 7, internal-metadata 8*, sti 8, column-comments 6*, statement-cache 6*, inverse-of 5, database-tasks 4, validates-associated 3*, association-default 2*, secure-token 2, validation-contexts 2, annotate 1, attribute-alias 1*, delegated-type 1, interval 1, query-cache 1, relation-extending 1, unscope 1, validation-reflection 1*.

`*` = new slug (not on the supplied list): scoping (ambient `scoping {}` blocks), query-logs, token-for (generates_token_for), association-deprecation, migration-copy (railties migration copying and timestamp validation), internal-metadata, column-comments, statement-cache, validates-associated, association-default (belongs_to default: lambda), attribute-alias, validation-reflection. `annotate`, `interval` already existed.

## Port (49)
belongs_to R01 loads via explicit load, assignment by FK, create_<assoc>, and belongs_to touch; locking default-zero version; migration advisory lock id and unknown-version error; or on a loaded relation.

## Remaining na
- R17 x6: validations_test (5 Ruby-only: mutable string, custom getter, class reopening, undefine_attribute_methods, validator DB-connection) and migration_version_matches_component_version.
- R15 x1: schema_dump_oid_type (per D58).
- R03 x1: lock_column_is_mass_assignable (`Person.new(p.attributes)`).

## Doubtful rows
- relation_scoping_test: all `scoping {}` rows are `deferred(scoping)`. Ambient scope is arguably in the owner's excluded "ambient" set, so these may be na or a typed scope-closure design.
- belongs_to build_*/create_* builder rows are `port` (two creates in a tx); `building_the_belonging_object*` and save-owner-saves-parent rows are autosave.
- nested_attributes "raise ArgumentError if not a hash" rows may be compile-fail.
- Bind-parameter to_sql rows (bind_params_to_sql_*) went to instrumentation; may be port if to_sql/plan exists.
- Migration table-name/prefix rows went to database-tasks.
