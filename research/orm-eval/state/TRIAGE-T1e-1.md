# T1e shard 1 of 8 triage

Reviewed: 851 rows in 24 manifests (batch1). Changed: 276 (each tagged `t1e:was:<old>`). `manifest.py lint` passes.

Final counts: port 132, compile-fail 30, na 117, deferred 572.

## Changed rows (old to new)
- port to deferred: 257 (schema-reflection 51, association-collection-writes 45, sti 43, collection-proxy 30, association-scope 19, ddl-if-exists 13, update-all-joined-expr 12, enum-rename 5, relation-merge 4, unique-constraint 4, virtual-table 4, pg-schemas 3, pg-extensions 2, reset-counters 2, change-table 2, date-extract 2, touch-columns 8, others 1 each)
- port to na(R12) 9 (insert_manager); port to na(R02) 1; port to compile-fail 3 (multi-table drop_table)
- na(R02) to na(R09) 3, na(R07) to na(R09) 1 (respond_to?, instance_variable_get)
- to port: 2 (merging symbol/string equality; before_save abort, tagged spec-ambiguous:6.8)
- deferred(collection-proxy) to association-scope 1, to association-collection-writes 1

## Patterns corrected
- Port rows that assert `foreign_keys`, `column_exists?`, `indexes`, `table_exists?` are deferred(schema-reflection).
- Collection `<<`, `=`, `delete(rec)`, `clear`, `replace` are deferred(association-collection-writes).
- Static association scopes with where/limit/group/includes are deferred(association-scope); order-only scopes stay port.
- Firm/Client/companies tests need STI, so deferred(sti).
- Relation update_all with joins is deferred(update-all-joined-expr).
- `*_if_exists`, `*_if_not_exists` are deferred(ddl-if-exists); `touch: :col` is deferred(touch-columns).
- Arel manager internals are na(R12); respond_to?/ivar tests are na(R09).

## Unsure
- before_save abort (callbacks) set to port; SPEC 6.8 ambiguous.
- Non-port has_many rows (collection-proxy and similar) were spot-checked only, not fully re-read.
- STI rows may also need other features; the first matching slug was used.
- update_all group/having string fragments and `update_all({})` left as port.
