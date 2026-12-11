# Verify 136 (base b26b08992): red at V3

V0, V1 and V2 pass. V3 fails on 10 tests. The associations binary built and ran here.

| Test | Where | Owner | State |
|---|---|---|---|
| change_schema add_column_with_postgresql_datetime_type | sqlite, sqlite-rev | XL | fixed in 67667a10e (after this base) |
| relations_r5 typecasting_where_with_array, relations_xp finding_with_subquery x2 | sqlite-rev | XK | fixed by sqlite-rev traces (D3028, after this base) |
| guide doctests copy_table (connections-and-schema) and fixtures table_as | guide | coordinator | fixed in 8a112930b, 7354c272f (hidden lines joined on one line; missing prelude/model) |
| joins_xc relations__test_find_all_with_join | sqlite-rev | XK | new: needs a sqlite-rev trace or an order-free check (L561 assert_includes) |
| loco-orm b7e_features postgres | loco-orm PG part of the sqlite run | XG | new: stack overflow (SIGABRT) |
| ui associations__eager__..._polymorphic_..._consistently | ui | XF | new: stderr changed after the eager_load argument rework |
