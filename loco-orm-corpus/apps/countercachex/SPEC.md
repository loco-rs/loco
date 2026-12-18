# countercachex (D1939)

Counter caches: a custom column name, a counter on both sides of a join model, counters after destroy /
delete / reassignment of the belongs_to, `reset_counters` over a has_many and a has_many through, and a
belongs_to with `touch: true` beside its counter. Tables: `posts` (taggings_count, tags_total), `tags`
(uses), `taggings`. Rails wins.

| Step | Does | Out |
|---|---|---|
| M01 | create taggings; counters after each | `[{op, posts, tags}]` |
| M02 | destroy one, `delete` (a callbacks-free row delete) another, `delete_all` a relation Cov: S.bulk.sizes | counters per op |
| M03 | reassign a tagging's post and tag Cov: S.null.heavy | counters |
| M04 | corrupt counters with SQL, `reset_counters(:taggings)` / through `:tags` Cov: S.rel.fanout | counters |
| M05 | `update_counters`, `increment_counter`/`decrement_counter` | counters |
