# stiassoc — associations and single-table inheritance (D1903)

Keepers own animals (`animals`, discriminator `kind`: `Dog`, `Puppy` < `Dog`, `Cat`, and base rows with
NULL). Toys point at their owner polymorphically (`owner_type`, `owner_id`); bones belong to dogs.
Fixed NOW 2026-03-01 12:00Z. Rails: `inheritance_column = "kind"`, `Puppy < Dog`.

| step | covers |
|---|---|
| S01 | `has_many :animals` (base), `:dogs`, `:cats` (subclasses) from one keeper |
| S02 | `includes(:animals, :dogs, :cats)`: each animal as its subclass (`kind`), subclasses filtered Cov: S.rel.fanout |
| S03 | a polymorphic reference to the STI base: `owner_type` stores `Animal` (base class), the base's `toys` Cov: S.rel.poly_unknown |
| S04 | `has_many :bones, through: :dogs`: read and preload Cov: S.rel.fanout |
| S05 | writes through `dogs`, `cats` and `animals` set `kind` and `keeper_id` |
| S06 | joins over STI links add the link's kinds only; the model counts |
| S07 | the polymorphic owner preloaded as its subclass; `Dog#toys` reads `owner_type = 'Animal'` Cov: S.rel.poly_unknown |
