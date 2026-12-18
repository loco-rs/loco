# Corpus app: cpkx2 (XJ, D2904)

Cov: `where(cpk => tuples)`: several tuples, `where.not`, and `exists?` with a tuple; `find_each` and `in_batches` walk the composite key in order; writes through a composite foreign key: `order.books.create` sets both columns; a three-column key: find, update, `ids`, destroy, and 6 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| D01 | `where(cpk => tuples)`: several tuples, `where.not`, and `exists?` with a tuple Cov: S.key.composite2, S.in.single |
| D02 | `find_each` and `in_batches` walk the composite key in order Cov: S.key.composite2, S.page.boundaries |
| D03 | writes through a composite foreign key: `order.books.create` sets both columns Cov: S.key.composite2 |
| D04 | a three-column key: find, update, `ids`, destroy Cov: S.key.composite3 |
| D05 | has_many through over composite foreign keys: reads, counts, a preload Cov: S.key.composite2, S.rel.fanout |
| D06 | `delete_by` / `destroy_by` with a tuple condition Cov: S.key.composite2 |
| D07 | `update_columns` style writes by key, then a reload Cov: S.key.composite2 |
| D08 | `find_or_create_by` on a composite key: found, then created Cov: S.key.composite2, E.race.unique |
| D09 | pluck, maximum, ordering and grouping over a composite key Cov: S.key.composite2, S.sort.ties |
| D10 | `book.order = order` writes both foreign-key columns; a missing key is not found Cov: S.key.composite2, S.null.in_predicate |
