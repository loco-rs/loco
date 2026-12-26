# Corpus app: uuidx2 (XJ, D2903)

Cov: `find_each(batch_size: 2)` walks the key order; `start:` and `finish:` bound it; `in_batches(of: 2)`: the keys of each batch, then `update_all` per batch; `first(2)`, `last(2)`, `ids`, `pluck` on a uuid key; a polymorphic reference with uuid keys: write, read, preload, and 5 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| W01 | `find_each(batch_size: 2)` walks the key order; `start:` and `finish:` bound it Cov: S.key.uuid, S.page.boundaries |
| W02 | `in_batches(of: 2)`: the keys of each batch, then `update_all` per batch Cov: S.key.uuid |
| W03 | `first(2)`, `last(2)`, `ids`, `pluck` on a uuid key Cov: S.key.uuid |
| W04 | a polymorphic reference with uuid keys: write, read, preload Cov: S.key.uuid, S.rel.poly_unknown |
| W05 | group and count by a uuid foreign key Cov: S.key.uuid |
| W06 | has_many through with uuid keys Cov: S.key.uuid |
| W07 | create with a given key, then touch / update_columns / destroy with dependent rows Cov: S.key.uuid |
| W08 | a key read back as text is the canonical lowercase form; `exists` and `find_by` by key Cov: S.key.uuid, S.str.case |
| W09 | `implicit_order_column = created_at` with every `created_at` equal: the key breaks the tie Cov: S.key.uuid, S.sort.ties |
