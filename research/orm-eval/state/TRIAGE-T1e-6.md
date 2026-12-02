# T1e shard 6 re-triage

Reviewed 851 triaged rows in 25 files (batch6). Rows changed: 161. Lint passes.

Port 308 -> 157. na(R12) 72 -> 112. na(R13) 8 -> 0 (invalid reason). schema-reflection 10 -> 29.
New: na(R03) 29, association-scope 19, relation-merge 10, bitwise-ops 6, association-collection-writes 8,
polymorphic 5, association-writers 1, insert-returning-columns 1 -> 4, upsert-expression-target 1 -> 4,
record-timestamps 4 -> 9, association-insert-all 6 -> 8, compile-fail 14 -> 16, autosave 137 -> 143.

Patterns corrected:
- Arel node/manager construction ported as port or na(R13): now na(R12) (column_definition, arel/table, to_sql).
- columns_hash and index_exists? assertions: schema-reflection.
- merge, static association scopes, string conditions and string orders: relation-merge, association-scope, na(R03).
- `<<`/push/delete on through associations: association-collection-writes.
- Argument-error-on-missing-conflict-target upserts: compile-fail. updated_on or record_timestamps: record-timestamps.
- Autosave "should not load association" rows: deferred(autosave).

Unsure (tagged spec-ambiguous): delete_all with group/having (4.2), insert_all of empty array (6.2),
counter cache on polymorphic belongs_to and through size (6.6).
