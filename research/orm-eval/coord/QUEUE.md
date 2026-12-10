# Work queue for the fixed unit pool (third coordinator, from 2026-12-10)

Pool policy (owner, 2026-12-10): a FIXED set of ten Sonnet cloud sessions, XA..XJ (UNITS.md, wave 3).
Do not create new sessions; when a unit reports done, send it the top unclaimed item below
(warm build cache, bootstrap already done). Re-use the unit's own branch; give it the next
free decision number (STATE.json next_decision) per new item. Keep all ten busy at all times.

## Always first after "base pushed" (each unit)
- merge `claude/zen-cerf-rrf4oa`, rerun own tests, report.

## Unclaimed (top = next)
1. PG triage, associations rows not run on PG since v104 (after verify 122 records PG results: rows with code r/s in associations).
2. PG triage, querying + arel rows (same).
3. PG triage, adapters + persistence + misc rows (same).
4. [CLAIMED XC 14:31, D1843] Corpus app "marketplace": decimal/money precision, rounding, sums, currency columns; SQLite vs PG numeric behaviour as Rails.
5. [CLAIMED XF 14:36, D1844] Corpus app "timekeeper": time zones, timestamp precision (6 vs 0), date/time/datetime columns, travel, touch, updated_at on no-op saves.
6. [CLAIMED XC 14:37, D1845] Corpus app "bulkops": insert_all/upsert_all (unique_by, returning, on_duplicate), update_all/delete_all with joins/limit/order, update_counters, in_batches.update_all.
7. [CLAIMED XA 14:37, D1846] Corpus app "locks": with_lock, lock!, pessimistic locking SQL, optimistic retries, advisory locks (PG), transaction isolation levels.
8. [DUPLICATE of 21] Guide claims audit: every "Things that look wrong" / "Unlike Rails" sentence in the guide checked against Rails source; fix code or text.
9. [CLAIMED XA 14:42, D1847] Compile-error quality: for the 20 most common newcomer mistakes (newcomer-trial-xj.md, KPI5 probes) make the first rustc error name the fix (diagnostic::on_unimplemented, #[deprecated] hints); ui stderr re-recorded on 1.98.
10. [CLAIMED XA 14:54, D1858] Benchmark: loco-orm-bench vs ActiveRecord on 3 corpus apps (wall time, queries issued); report N+1 or extra-statement regressions as findings with tests.
11. [CLAIMED XC 14:42, D1848] Corpus app "callbacks": full callback order across save/create/update/destroy/touch/commit/rollback, halting with throw(:abort), conditional (if/unless) callbacks, after_*_commit across several records in one transaction, around callbacks.
12. [CLAIMED XF 14:44, D1850] Corpus app "validations": uniqueness (scope, case_sensitive, conditions), presence of associations, numericality/length/format/inclusion, custom validators, validate on: contexts, errors.details/full_messages.
13. [CLAIMED XA 14:45, D1851] Corpus app "attributes": attribute API custom types, normalizes, serialize/store/store_accessor, enum (prefix/suffix/scopes/validate), readonly attributes, attr changes (saved_changes, previous_changes, will_save_change_to).
14. [CLAIMED XJ 14:47, D1852] Corpus app "inheritance": delegated_type, STI with custom inheritance_column, abstract classes, becomes/becomes!, type casting of STI on find, polymorphic over STI.
15. [CLAIMED XC 14:48, D1853] Corpus app "replicas": connected_to roles (reading/writing), prevent_writes, replica lag tolerance where Loco has it; whatever multi-db Loco supports, compared with Rails.
16. [CLAIMED XF 14:43, D1849] default_timezone :local as a per-connection option (bind/decode/arrays/ranges/COPY/literals), code after base merge.

17. [CLAIMED XE 14:50, D1854] Corpus app "migrations": 15+ migrations, live + dumped schema compared after each.
18. [CLAIMED XA 14:51, D1855] Corpus app "scopes": default_scope (and unscoped/unscope), named scopes with args, scope chaining, merge, rewhere/reorder/reselect, none, extending, scoping blocks where Loco has an equivalent.
19. [CLAIMED XH 14:53, D1857] Corpus app "json": as_json/to_json/serializable_hash options (only/except/methods/include), JSON columns round trip, ActiveModel::Serializers equivalents in Loco.
20. [CLAIMED XC 14:52, D1856] Corpus app "counters": counter_cache on create/destroy/reassign/polymorphic, reset_counters, counter_cache with touch, custom counter column names.
21. Guide claims audit (was item 8): every "Unlike Rails"/"Things that look wrong" sentence checked against Rails; coordinate text edits with XH.
22. [CLAIMED XC 14:54, D1859] Corpus app "nested": accepts_nested_attributes_for (allow_destroy, reject_if, limit, update_only), autosave on has_many/has_one/belongs_to, dependent: destroy/delete_all/nullify/restrict_with_error/restrict_with_exception/destroy_async.
23. [CLAIMED XI 14:55, D1860] Corpus app "preload": includes/preload/eager_load choice, strict_loading (model, association, n_plus_one_only), preload of polymorphic + through, query counts asserted per step.
24. [CLAIMED XA 14:59, D1862] Corpus app "advquery": with/with_recursive CTEs, subqueries in where/from, group/having/count by multiple columns, pluck/pick/ids, find_each/find_in_batches order + cursor, explain output shape.
25. [CLAIMED XG 15:06, D1864] Corpus app "txn": nested transactions (requires_new, joinable: false), after_commit/after_rollback ordering across nesting, rollback via raise ActiveRecord::Rollback, isolation levels, transaction callbacks on touch.
26. [CLAIMED XF 15:02, D1863] Corpus app "encrypt": encrypts (non-deterministic/deterministic, ignore_case, downcase), key rotation (previous keys), querying encrypted columns, unencrypted-data support; coordinate with XF EXPECTED_DIFF SC15.
27. [CLAIMED XA 15:14, D1866] Corpus app "cpk": composite primary keys (query_constraints, find with array ids, associations over composite FKs, update/destroy by cpk, cpk in insert_all/upsert_all).
28. [CLAIMED XF 15:07, D1865] Corpus app "dirty": changes/changed?/attribute_was/saved_changes/previous_changes/will_save_change_to/saved_change_to after save/reload/rollback, restore_attributes, partial updates (only changed columns in UPDATE).
29. [CLAIMED XG 15:15, D1867] Corpus app "shards": connected_to(shard:), horizontal sharding config, shard swapping with roles, prohibit_shard_swapping.
30. [CLAIMED XA 15:17, D1868] Corpus app "tokens": has_secure_password (+ authenticate_by), has_secure_token, signed_id/find_signed, generates_token_for/find_by_token_for with expiry and invalidation on attribute change.
31. [CLAIMED XF 15:17, D1869] Corpus app "habtm": has_and_belongs_to_many (join table naming, <<, delete, clear, ids=, uniq), has_many :through with source/source_type, through-of-through writes and errors.
32. [CLAIMED XG 15:19, D1870] Corpus app "querycache": query cache within a block/request (hit counts, invalidation on write, uncached), schema cache load/dump, ignored_columns, attr_readonly, readonly records.
33. [CLAIMED XF 15:20, D1871] Corpus app "querylogs": QueryLogs tags (application/controller/action/job + custom), prepend vs append, SQL comment format; annotate/optimizer_hints on relations.
34. [CLAIMED XG 15:25, D1873] Corpus app "polymorphic": polymorphic belongs_to (type column, preload across types, where(assoc: record), inverse_of), has_many as:, has_one as:, delegated_type queries.
35. [CLAIMED XF 15:24, D1872] Corpus app "sti": STI with type column, sti_name/find_sti_class, base_class queries, subclass scopes and validations, becomes on STI, abstract_class in the hierarchy, type in insert_all.
36. [CLAIMED XF 15:27, D1874] Corpus app "touch": touch on belongs_to (touch: true, touch: :column), touch_later, no_touching blocks, touch with time argument, timestamps on insert_all/upsert_all (record_timestamps), cache_key/cache_version.
37. [CLAIMED XG 15:28, D1875] Corpus app "errors": ActiveModel::Errors API (add/where/import/merge!, full_messages_for, details, generate_message with i18n default keys), error class mapping for every DB constraint (NotNull, Unique, FK, Check, Value too long, Range) on SQLite and PG.
38. [CLAIMED XB 15:30, D1876] Corpus app "enumsx": enum edge cases (integer/string backing, default, validate: true, instance_methods: false, scopes: false, _prefix/_suffix, enum in where with symbol/array/nil, invalid assignment raising ArgumentError vs validation).
39. Query-log comments on COMMIT/ROLLBACK (XF D1871 QL16 XDIFF): own transaction control in driver/ (raw BEGIN/COMMIT/ROLLBACK with drop-safe rollback, or sqlx begin_with if it covers commit text) so control statements carry QueryLogs tags as Rails does. After base merge; full tx test sweep on SQLite+PG required.
40. [CLAIMED XD 15:30, D1877] Corpus app "uuid": uuid primary keys (PG gen_random_uuid default, SQLite string/blob), implicit_order_column, first/last ordering with uuid pk, uuid FKs, find with malformed uuid (PG error vs nil).
41. [CLAIMED XA 15:31, D1878] Corpus app "fixtures": fixture loading (labels -> ids, association by label, polymorphic labels, ERB, defaults/DEFAULTS, $LABEL, timestamps auto-filled), fixtures across FKs (disable referential integrity), ActiveRecord::FixtureSet.identify parity.
42. [CLAIMED XJ 15:33, D1880] Corpus app "views": models backed by views (readonly, primary_key set), materialized views refresh (PG), create_view/drop_view in migrations and dumps, scenic-style versioned views where Loco has them.
43. [CLAIMED XD 15:34, D1881] Corpus app "pgtypes": PG arrays (any/all/overlap/contains, array_append), ranges (overlaps, contains, exclusion constraints), enums (create_enum, add_enum_value, rename), interval, money, inet/cidr querying; compare value round-trips and query results.
44. [CLAIMED XG 15:34, D1882] Corpus app "sanitize": where with ?/named binds, arrays and ranges in binds, sanitize_sql_like (escape chars), sanitize_sql_array, Arel.sql in order, quoting of strings/dates/booleans/nil per adapter, LIKE/ILIKE matches; compare SQL text and results.
45. [CLAIMED XB 15:36, D1883] Corpus app "calcs": count/sum/average/minimum/maximum result types (Integer, BigDecimal, Float, Date) per adapter, count(distinct), count(:all) with group/select, calculate on joined + grouped relations, having with aggregates, pluck of expressions, async_* equivalents if Loco has them.
46. [CLAIMED XH 15:37, D1884] Corpus app "collections": has_many collection API: build/create/create!/new on association, size vs length vs count (loaded/unloaded), empty?/any?/many?, first/last on loaded vs unloaded, delete vs destroy on through, replace, reload/reset, association extensions (extend:, block methods).
47. [CLAIMED XF 15:37, D1885] Corpus app "lifecycle": destroy/destroy!/delete/destroy_by/delete_by/destroyed?/frozen?/persisted?/new_record?/previously_new_record? across create, save failure, destroy, rollback; increment!/decrement!/toggle!; update_attribute vs update_column(s).
48. D1861 (1): PG default primary key bigserial (identity opt-in), reflection/dump of both; snapshots and goldens in the same commit; drop the migrations-app EXPECTED_DIFF. After base merge.
49. D1861 (2): t.timestamps and soft_delete follow datetime_type (default timestamp(6)); decode both timestamp kinds into DateTime<Utc>; drop the EXPECTED_DIFF. After base merge.
50. D1861 (3): stop emitting SQLite loco_len_*/loco_range_* CHECKs (Rails emits none); re-point tests; drop the EXPECTED_DIFF and the errors-app constraint-name workaround. After base merge.
51. [CLAIMED XA 15:38, D1886] Corpus app "async": load_async on relations, async_count/async_sum/async_pluck/async_pick/async_ids, async query executor behaviour (results equal, errors surfaced at read), in a transaction (runs inline as Rails).
52. [CLAIMED XD 15:40, D1887] Corpus app "pool": connection pool (size, checkout_timeout error class and message, with_connection, lease/release across threads/tasks, pool stat), reaping, disconnect!/reconnect!, verify! after server restart where testable.
53. [CLAIMED XG 15:41, D1888] Corpus app "dbcascade": FK on_delete cascade/nullify/restrict and on_update in the database vs dependent: options; deferrable FKs (PG) and deferred constraint errors at COMMIT; disable_referential_integrity.
54. [CLAIMED XH 15:41, D1889] Corpus app "sqllog": SQL log line format (Model Load (x ms) SELECT ... [["id", 1]]), binds rendering, sql.active_record notification payload fields (name, sql, binds, type_casted_binds, cached, async, row_count), verbose_query_logs.
55. [CLAIMED XJ 15:42, D1890] Corpus app "normalizes": normalizes (apply_to_nil, multiple attrs, normalize_value_for), where/find_by using normalized values, normalization on assignment vs save, interaction with validations and encryption.
56. [CLAIMED XE 15:42, D1891] Corpus app "whereassoc": where.associated / where.missing (nested), joins with conditions on associated tables via hash, merge of an association scope, where(author: record) / where(author_id:) across belongs_to and polymorphic, exists? through associations.
57. [CLAIMED XA 15:43, D1892] Corpus app "ordering": in_order_of (with nil, filter: false), order nulls first/last per adapter, order by association column, reverse_order on complex orders, implicit order for first/last/take, order with Arel functions (lower), distinct + order.
58. [CLAIMED XE 15:45, D1893] Corpus app "findcreate": find_or_create_by / find_or_create_by! / create_or_find_by (unique race semantics) / find_or_initialize_by / first_or_initialize / first_or_create, exists?/any?/none?/one?/many? on relations, find_sole_by/sole.
59. [CLAIMED XB 15:46, D1894] Corpus app "composedof": composed_of value objects (mapping, constructor, converter, allow_nil), where with a value object, immutability, plus attribute API value objects as the modern equivalent.
60. [CLAIMED XG 15:46, D1895] Corpus app "typecast": assignment casting from strings (integer from "12abc", " 12 ", "1e3"; boolean from "0"/"f"/"off"/""; date/time parsing incl. invalid; decimal from strings), *_before_type_cast, *_came_from_user?, read_attribute vs public reader.
61. [CLAIMED XB 15:48, D1896] Corpus app "tenancy": tenant scoping by default_scope + Current attributes equivalent, PG schema-per-tenant via search_path switching (connected_to / schema_search_path), table_name_prefix per tenant.
62. [CLAIMED XJ 15:49, D1897] Corpus app "aliases": alias_attribute (reads, writes, where/order/pluck/group/select with the alias, dirty methods on the alias), attribute name mapping in errors and as_json.
63. [CLAIMED XH 15:49, D1898] Corpus app "readonlyx": readonly? on records loaded via joins/select (Rails marks readonly), readonly relations, strict_loading + readonly together, update/destroy refusal error classes and messages.
64. [CLAIMED XB 15:52, D1899] Corpus app "explain": explain output per adapter (EXPLAIN, EXPLAIN ANALYZE options on PG, explain on relations with includes = one explain per query), shape compared not costs.
65. [CLAIMED XJ 15:55, D1900] Corpus app "concurrency": optimistic lock retry loops, StaleObjectError details, lock_version with update_columns/touch/increment!, concurrent upserts, with_lock reload semantics, advisory locks (PG) across sessions.
66. [CLAIMED XF 15:55, D1901] Corpus app "statements": prepared statement use (PG prepared_statements true/false), statement cache eviction, statement_limit, binds vs inline literals in to_sql vs executed SQL.
67. [CLAIMED XG 15:55, D1902] Corpus app "selfref": self-referential associations (parent/children trees, has_many through self join, counter_cache on self, recursive CTE traversal, dependent destroy down a tree, aliasing of the same table twice in joins).
68. [CLAIMED XH 16:00, D1903] Corpus app "stiassoc": associations declared on STI subclasses and on the base, preload across subclasses, polymorphic to an STI base (stored base_class name), has_many through an STI model.
69. [CLAIMED XB 16:00, D1904] Corpus app "defaults": DB defaults vs attribute defaults (attribute :x, default: / proc), defaults on new vs create, default functions (now(), gen_random_uuid()) reflected after create (RETURNING), virtual/generated columns read after write.
70. [CLAIMED XH 16:03, D1908] Corpus app "largedata": text/blob sizes, binary round trip with NUL bytes, very long strings, unicode (4-byte emoji, combining marks) in where/like/order/length per adapter, collation-sensitive ordering.
71. (post-merge) Write LEFT OUTER JOIN as Rails does (XB D1899 flagged: loco writes LEFT JOIN); re-record the affected SQL snapshots in one commit; drop the explain app's normalisation.
72. [CLAIMED XA 16:00, D1905] Corpus app "predicates": where with ranges (endless/beginless, exclusive), where.not with NULLs (NOT IN containing NULL, where.not(a: nil, b: 1) NAND semantics), or/and/not combinations and their parenthesisation, where with arrays containing nil, matches/LIKE escaping per adapter.
73. [CLAIMED XG 16:01, D1906] Corpus app "schemacache": columns_hash/column_names after a migration in-process, reset_column_information, schema cache dump/load, ignored_columns (excluded from select * and errors on write), attribute_names on new vs loaded.
74. [CLAIMED XJ 16:02, D1907] Corpus app "nplusone": strict_loading_by_default, strict_loading mode :n_plus_one_only, strict_loading on associations (has_many strict_loading: true), action_on_strict_loading_violation log vs raise, preload clearing the violation.
75. [CLAIMED XA 16:04, D1909] Corpus app "attrtypes": custom attribute types via the attribute API (cast/serialize/deserialize, changed_in_place?), registered types, attribute overriding a DB column type, type of virtual attributes in where/pluck.
76. [CLAIMED XB 16:06, D1910] Corpus app "datetimes": datetime precision (usec round trip, truncation per adapter), time_zone_aware_attributes, date vs datetime vs time columns, time-only column reads, where with Time/Date/ranges across DST, Date + 1 arithmetic in queries.
77. [CLAIMED XH 16:07, D1911] Corpus app "bulkwrites": update_all/delete_all with joins, limit, order (subquery forms per adapter), update_counters, update_all with SQL fragments and hashes, touch_all, returned row counts.
78. [CLAIMED XH 16:09, D1912] Corpus app "txcallbacks": after_commit/after_rollback in nested transactions and savepoints (requires_new), callbacks on records saved twice in one tx, after_commit on destroy, transaction-local state rollback (id/new_record? restored), raise in after_commit.
79. (post-merge, XH, D1908 ruling) SQLite LIKE follows Rails: drop `PRAGMA case_sensitive_like=ON` (driver/sqlite.rs), render `like` as plain LIKE on SQLite (adapter-defined ASCII case folding, as Rails' `matches(.., true)` does); D49 superseded on SQLite, PG unchanged. Re-pin the tests that assert SQLite case sensitivity; largedata D06/D08 then 0 diffs.
80. (post-merge, XH, D1911 ruling) `update_all` is a bare UPDATE as in Rails (no updated_at stamp); stamping becomes opt-in (`.touch()`), `.no_touch()` removed; re-pin the callers; basics §5.4 divergence note removed; bulkwrites B08 then 0 diffs.
81. [CLAIMED XJ 16:10, D1913] Corpus app "inverses": automatic inverse detection (has_many/belongs_to, has_one), inverse_of explicit and false, object identity through the inverse after load/preload/build, scopes that disable automatic inverses, inverse with polymorphic.
82. [CLAIMED XH 16:11, D1914] Corpus app "finders": find with an array (order preserved? per Rails), find_by!/take!/first!/last! errors and RecordNotFound messages (model, primary key, id), sole/find_sole_by (SoleRecordExceeded), first(n)/last(n) with and without order, find on a relation with limit.
83. [CLAIMED XE 16:11, D1915] Corpus app "attrassign": assign_attributes/attributes=, UnknownAttributeError message, write_attribute/[]=, has_attribute?, attribute_present? (blank strings), attributes hash for loaded vs selected-subset records, MissingAttributeError on partial select.
84. [CLAIMED XB 16:12, D1916] Corpus app "dupclone": dup (new record, no id, timestamps cleared), clone (same id, shared attributes), becomes/becomes! between STI classes, dup with dirty state, initialize_dup hooks, saving a dup.
85. [CLAIMED XC 16:13, D1917] Corpus app "callbackhalt": throw(:abort) in before_* callbacks (save/create/update/destroy return false, save! raises RecordNotSaved with Rails message), halting order, after_* not run, prepend: true ordering, callbacks on update_column/update_columns (skipped), around callbacks.
86. [CLAIMED XH 16:15, D1918] Corpus app "uniqueness": validates uniqueness with scope, case_sensitive false, conditions, on: create/update, allow_nil, uniqueness vs DB unique index race (RecordNotUnique message), errors.details shape.
87. Corpus app "pagination": limit/offset edge cases (offset without limit per adapter, limit 0, negative), keyset pagination via where(id > x).order(:id), in_batches with of/start/finish/order: :desc, each_slice over find_each, count on a limited relation (subquery).
88. Corpus app "groupcalc": group by multiple columns, having with aggregates, count(:distinct), sum on joins (duplicated rows), group + order by aggregate, calculations on associations (has_many through), pluck with group.

## Coordinator-only (not for units)
- bootstrap.sh: install AR gems (bundle install) and psycopg[binary] (protected script, own decision).
- merge CO 19b555acd after verify 122 (drop duplicate D1954 row).
- republish status page from verify 122.

## Coordinator decisions reserved
- D1861 (coordinator): PG primary key identity vs Rails bigserial; datetime column type timestamptz vs Rails `datetime_type` (default timestamp(6)); SQLite loco_len/loco_range CHECKs Rails does not emit. Flagged by XE's migrations app (D1854); XE carries them as EXPECTED_DIFF until decided.
- D1879 (coordinator): MessageVerifier wire format (signed_id / generates_token_for / has_secure_token envelopes): Rails' base64-JSON message + HMAC-SHA1/configurable digest vs Loco's HMAC-SHA256 over JSON. Flagged by XA (D1868). Byte-compatible tokens would let a Loco app verify tokens a Rails app signed; it invalidates existing Loco tokens.
