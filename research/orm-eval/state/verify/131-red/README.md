# Verify 131 (base 90bb613ff): red at V3

V0-V2 pass. V3 failures (7, all known and routed):

- conformance sqlite + rev: fixtures_loader reset_pk x3. PG-only rows panicked in Cx::new on SQLite. Fixed on base by XP (eebce08f4: the oracle serves them as skips on SQLite).
- loco-orm sqlite: ag_change_column x2 (string_to_array_on_an_empty_table, using_replaces_the_default_cast). These were stale tests after XG's Rails USING rule; fixed on base.
- conformance sqlite-rev only: strict_loading habtm eager-load x2 (L655, first difference at .attributes.id). Order-dependent row choice in habtm eager_load. Routed to XF.

Raw output is kept outside the repo (scratchpad verify131-raw).
