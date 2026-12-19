# TRIAGE T1e shard 2/8

Reviewed: 851 triaged rows across 24 manifest files (bodies read, not names). Changed: 137 (13 files). Each changed row carries `t1e:was:<old>`.

Status counts (reviewed rows), old -> new: port 286 -> 195, na 167 -> 245, deferred 369 -> 388, compile-fail 29 -> 23.

Patterns corrected:
- port -> na(R03): 56 rows using string where/order/select/join/from (SPEC-CAPS lines 80, 116, 132, 166, 189).
- port -> na(R12): 10 Arel-node or arel_table rows; deferred(is-distinct-from) -> na(R12) for 2.
- port -> deferred(in-batches-relation / batches-range / batches-order): 17 batch rows needing relation or range forms the SPEC lacks.
- port -> deferred(validate-changeset): 4 persisted-record valid? rows.
- database-tasks / explain / schema-dump -> na(R09): 11 stub-only rows; explain -> instrumentation (9).
- compile-fail -> deferred(unique-*) / batches-order: 5 rows where the feature is NOT IN, so no type to reject.
- compile-fail <-> na(R04): string-coercion rows.

Unsure: uniqueness_validation_test row 3 (tag `spec-ambiguous:6.8`, Option field skipping rules). Slugs invented: like-escape-char, validate-changeset, internal-metadata, batches-order, batches-range, batches-order-check, in-batches-relation, unique-conditions, unique-constraint, statement-cache, instrumentation, autosave, sti, scoping. Mixed string/hash rows (e.g. relations_test 108) were left as port.

`manifest.py lint`: ok.
