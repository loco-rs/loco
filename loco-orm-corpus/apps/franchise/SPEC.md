# Franchise corpus app (D1836, unit XE)
Franchises, stores keyed by (franchise_id, number), employees / sales / sale_items linked to them by composite
foreign keys, and shifts addressed by `query_constraints` (franchise_id, id). Steps F01..F18 stress composite
primary keys, `find` with key tuples, has_many / belongs_to over composite foreign keys, preload, eager_load, joins,
`missing`, has_many through a composite link, counter caches and `touch` over a composite link, dependent destroy
chains, `first` / `last` / `find_each` ordering by every key column, and `query_constraints` on update and destroy.
