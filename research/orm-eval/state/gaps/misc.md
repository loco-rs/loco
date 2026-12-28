# Gaps of the rows checked again (D4052)

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| transactions | `keyless-callbacks`: transactions__test_transaction_rollback_with_primarykeyless_tables | commit callbacks on a model without a key (`Callbacks` needs a key). The port runs on a model without the `after_commit` of Rails' and checks the rollback | callbacks that get the row and no key | §6.9 |
| associations | - | `polymorphic-undeclared-type`: a row whose type column names a model the field does not declare is `Error::Decode` for every read; Rails loads it and raises `NameError` when the association is read | the field is an enum with one variant per target, so it needs a variant that holds any other type and key, which every exhaustive `match` would have to name: a change of the field's design. Declare the type | - |
| quoting | `integral-decimal-literal`: quoting__test_quote_bigdecimal | an integral decimal in inlined SQL is `1`, Rails writes `1.0` (`BigDecimal#to_s("F")`). The literal does not know whether the column has a scale (D6320) | a literal that knows the scale of its column | - |

`ported_rows_b.tsv` has the verdict of every row read again. A note says what was found before the fix, so a
`weaker` or `reachable` row is mended.

Not marked in a test: a reading role renamed with `with_default_roles` ignores a database added with `connect_named`
and reads from the writing one
(`connection_adapters__connection_handlers_multi_db__test_establish_connection_using_3_levels_config_with_non_default_handlers`
uses the `replica_url` form, which is right).
