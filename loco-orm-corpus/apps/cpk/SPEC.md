# Cpk corpus app (D1866)
Orders keyed by `(shop_id, id)`, books keyed by `(author_id, id)` that belong to an order over `(shop_id, order_id)`, and items with a plain key and `query_constraints :shop_id, :id`. Steps C01..C18 follow CONVENTIONS; one database per side, the writing steps (C10 to C17) after the reads.

| step | covers |
|---|---|
| C01, C02 | `find([a, b])`; `find` with an array of arrays (request order, a missing key raises `not_found`) |
| C03 | `where([:shop_id, :id] => [[..], ..])` and its negation Cov: S.key.composite2, S.in.single |
| C04, C05 | `id`, `to_param` (`2_1`), `to_key`, `ids`; `first` / `last` / `first(n)` order by every key column |
| C06 to C09 | `has_many` / `belongs_to` over `foreign_key: [..]`, preloading, joins both ways |
| C10 to C14 | update, `update_all` by tuple, `reload`, `destroy`, `dependent: :delete_all` over a composite foreign key |
| C15, C16 | `insert_all` (duplicates skipped), `upsert_all(unique_by: [:shop_id, :id])` |
| C17 | `query_constraints`: the row is addressed by `(shop_id, id)`, an update after the shop changed touches nothing Cov: S.key.composite2 |
| C18 | `exists?`, `count`, grouped count Cov: S.key.composite2 |

`exists?` of a composite key takes its columns by name in Rails (`exists?(shop_id: 1, id: 2)`; an array is read as SQL plus binds); Loco's typed form is `contains((1, 2))`.
