# Verify 135 (base 41152ffbc): red at V3

V0, V1 and V2 pass. V3 fails with 11 test failures; the associations binary built and ran here (1705 pass in sqlite-rev).

| Test | Where | Owner | State |
|---|---|---|---|
| change_schema add_column_with_postgresql_datetime_type | sqlite, sqlite-rev | XL | fix requested (check L292 on all dialects, drop dialects line) |
| crypto_messages serializer_detects_* x2 | loco-orm sqlite | XB | fixed in 5855e1644 (merged after this base) |
| strict_loading habtm x2 | sqlite-rev | XK | fixed by sqlite-rev traces (D3025, merged after this base) |
| xq_relation_inspect x3 | sqlite-rev | XK | same |
| relations_r5 typecasting_where_with_array | sqlite-rev | XK | new: needs a sqlite-rev trace or an order-free check |
| relations_xp finding_with_subquery, _with_binds | sqlite-rev | XK | new: same |

failing.txt lists the failing lines. Raw logs were not kept in the repository.
