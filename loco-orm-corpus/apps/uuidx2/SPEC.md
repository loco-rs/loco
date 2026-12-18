# Corpus app: uuidx2 (XJ, D2903)

Cov: `find_each(batch_size: 2)` walks the key order; `start:` and `finish:` bound it; `in_batches(of: 2)`: the keys of each batch, then `update_all` per batch; `first(2)`, `last(2)`, `ids`, `pluck` on a uuid key; a polymorphic reference with uuid keys: write, read, preload, and 5 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| W01 | `find_each(batch_size: 2)` walks the key order; `start:` and `finish:` bound it |
| W02 | `in_batches(of: 2)`: the keys of each batch, then `update_all` per batch |
| W03 | `first(2)`, `last(2)`, `ids`, `pluck` on a uuid key |
| W04 | a polymorphic reference with uuid keys: write, read, preload |
| W05 | group and count by a uuid foreign key |
| W06 | has_many through with uuid keys |
| W07 | create with a given key, then touch / update_columns / destroy with dependent rows |
| W08 | a key read back as text is the canonical lowercase form; `exists` and `find_by` by key |
| W09 | `implicit_order_column = created_at` with every `created_at` equal: the key breaks the tie |
