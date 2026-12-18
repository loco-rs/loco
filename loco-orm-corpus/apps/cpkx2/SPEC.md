# Corpus app: cpkx2 (XJ, D2904)

Cov: `where(cpk => tuples)`: several tuples, `where.not`, and `exists?` with a tuple; `find_each` and `in_batches` walk the composite key in order; writes through a composite foreign key: `order.books.create` sets both columns; a three-column key: find, update, `ids`, destroy, and 6 more steps (table below).

Steps run in id order on one database per side; the Loco binary is compared with the recorded ActiveRecord side (Rails wins).

| id | what |
|---|---|
| D01 | `where(cpk => tuples)`: several tuples, `where.not`, and `exists?` with a tuple |
| D02 | `find_each` and `in_batches` walk the composite key in order |
| D03 | writes through a composite foreign key: `order.books.create` sets both columns |
| D04 | a three-column key: find, update, `ids`, destroy |
| D05 | has_many through over composite foreign keys: reads, counts, a preload |
| D06 | `delete_by` / `destroy_by` with a tuple condition |
| D07 | `update_columns` style writes by key, then a reload |
| D08 | `find_or_create_by` on a composite key: found, then created |
| D09 | pluck, maximum, ordering and grouping over a composite key |
| D10 | `book.order = order` writes both foreign-key columns; a missing key is not found |
