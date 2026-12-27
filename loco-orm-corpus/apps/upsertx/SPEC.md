# upsertx — insert_all / upsert_all shapes (queue 116, D2301)

Table `parts` (`sku` unique, `code` unique, `name`, `qty`, `price`), three seeded rows. Steps run in order on one database.
Rails spells the conflict target `unique_by: :sku` or by an index name; Loco takes typed columns only (SPEC §12 row 75), so the
Ruby side passes the column and, in X04, the index name of the same index.

| step | covers |
|---|---|
| X01 | `insert_all` (`ON CONFLICT DO NOTHING`): a duplicate sku is skipped, a new row lands Cov: S.bulk.dup_in_batch |
| X02 | `upsert_all(unique_by: :sku)` default: every non-key column of a conflicting row is updated Cov: S.bulk.dup_in_batch |
| X03 | `update_only: [:qty]`: only that column changes on a conflict, a new row is inserted whole Cov: S.bulk.dup_in_batch |
| X04 | conflict on the other unique index (`code`), by column and by index name Cov: S.bulk.dup_in_batch, E.violation.unique |
| X05 | `returning: [:id, :sku]` rows, and `returning: false` Cov: S.bulk.sizes |
| X06 | `on_duplicate: Arel.sql("qty = parts.qty + excluded.qty")`: an expression of the stored and proposed row Cov: S.bulk.dup_in_batch |
| X07 | final rows |
