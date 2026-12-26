# Verify 143 (base 454cb79ff), first full keep-going run after every unit's FIX DONE

31 failures (failing.txt). V5 was cut off by the 2-hour runner limit after all tests had run. Raw output is kept off the repository (19 MB).

Routed as one bulk round (12 Dec ~00:15 UTC):
- XL: loco-orm DDL expectations after the Rails-order column spec (5dc9525de): 13 PG + money_ops SQLite.
- XD: pool timeouts x2, kpi12 pre_cancel, kpi15 cancelled_insert_many, kpi12 app_social.
- XA: database_version_with_null_pool, query_interruption (PG).
- XB: conformance lib sql::tests star_vs_columns, the_arel_schema_parses_in_order (all dialects).
- XP: scoping_with_klass_method (sqlite-rev).
- Already fixed after this base: the 2 sqlite-rev eager rows (XA 53c18395), hmt_xn merge_join (XN 739167f8).
