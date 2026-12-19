# Ordering corpus app (D1892)
Authors and books (10 rows: NULLs in `format` and `rating`, mixed-case titles, `position` shuffled against `id` as the model's `implicit_order_column`). Rails and Loco read the same file; every step returns ids (or titles) in the order the statement returned them. Steps O01..O18 follow CONVENTIONS.

| step | covers |
|---|---|
| O01..O05 | `in_order_of`: strings, nil among the values, `filter: false` (`in_order_of_unfiltered`), no values, the key with an unknown value |
| O06..O08 | NULL placement: `nulls_first` / `nulls_last` in both directions, and the adapter default with none (SQLite NULL smallest, PostgreSQL largest) |
| O09, O10 | order by an association's column through `join`; `reorder` after a joined order |
| O11..O13 | `reverse_order`: plain, mixed directions, NULL placement, `LOWER(..)` (a function node), no order at all (implicit order column, then key; also for a `select`) |
| O14 | `reverse_order` with no order, no implicit order and no key: `IrreversibleOrderError`, Rails' message Cov: S.key.none |
| O15 | `first`/`last`/`first(n)`/`last(n)` use `implicit_order_column` then the key; an explicit order wins Cov: S.sort.ties |
| O16, O17 | `lower(..)` against the plain order; `distinct` with an order |
| O18 | orders accumulate, `reorder` replaces, `reverse_order` after `reorder` Cov: S.sort.ties |

Not mirrored: Rails' *string* orders (`order("lower(a, b)")`, `"x NULLS FIRST"`) that `does_not_support_reverse?` refuses (`query_methods.rb:2064`) have no Loco form: an order is a typed term, which always reverses.
