# selfref: self-referential tables (queue 67, D1902)

A category tree (`parent_id`, `children_count` counter cache, `dependent` down the tree) and a follow graph (`users`,
`follows`, `has_many :through` the same table twice). The same table aliased in joins: the SQL text is compared with Rails' alias
names (`children_categories`, `parents_categories`, `following_users`).

| step | covers |
|---|---|
| Z01 | roots, children, parent, siblings |
| Z02 | counter cache on self: create, reparent, delete |
| Z03 | recursive traversal: descendants and ancestors in one statement |
| Z04 | followers and following through the join table, preloaded |
| Z05 | `dependent` destroy down a tree, counters of the parent |
| Z06 | the join SQL of the self tables, alias names |
