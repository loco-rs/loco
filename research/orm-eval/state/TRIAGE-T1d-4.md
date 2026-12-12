# TRIAGE T1d batch 4

529 rows moved under D61 (23 files). Old: R01 110, R14 118, R18 73, R13 60, R10 51, R11 40, R05 39, R06 27, R08 11.

New: port 76, compile-fail 2, na(R03) 1, na(R09) 3, na(R16) 2, na(R17) 1, deferred 444.

Slugs: inverse-of 83, database-tasks 66, signed-id 37, sti 36, association-collection-writes 26, schema-reflection 23, autosave 22, deprecated-associations 17, alias-attribute 14, default-scope 14, dirty-tracking 13, query-constraints 12, query-cache 10, statement-cache 10, scoping 8, explain 8, nested-attributes 6, time-zone-aware 5, unscope 4, transaction-callbacks 4, serialized-json 4, virtual-attributes 4, i18n-messages 4, association-callbacks 3, async-load 3, association-validation 3, schema-dump 2, change-table-bulk 2, multi-db 1.

New slugs: association-collection-writes (build/create/push/replace/ids setters on a collection), alias-attribute, virtual-attributes, scoping (Rails `scoping {}`), deprecated-associations (Rails 8.1 `deprecated: true`), statement-cache, association-validation (validates length/associated on an association).

Every changed row has `decision = "D61"` and a `was:na(Rnn)` tag; the one R17 row (calculations `having_with_strong_parameters`) also has `r17:strong-parameters`.

Doubtful:
- R01 `port` rows assume the loaded `Vec` is the loaded state (relations_test size/any/many/first, calculations pluck/ids on a loaded relation).
- hmt through writes: `port` only where SPEC 5.2 attach/detach or 5.5 polymorphic applies. Cpk and nonstandard-key rows are port on a skim.
- hmt R18 `no_pk_join_table_*` are port, but may need attach on a join model with no key.
- transactions R11 `*_after_rollback` mapped to transaction-callbacks (record-state restore); could be port.
- relations 1633 (create_or_find_by on a collection of an unpersisted owner) is compile-fail.
- defaults R10: schema-reflection for default-on-new reads; port may be right if the DB default is applied on insert.
- select 187 (`select("posts.*")`) is na(R03).
