# Scopes corpus app (D1855)
Authors and articles. `Article` has `default_scope { where(deleted: false) }` (two of the ten seed rows are soft-deleted),
`scope :published`, `scope :popular, ->(n)`, `scope :titled, ->(prefix)` and a `Pagination` extension; `Author has_many :articles`
(default-scoped) and `all_articles` (`unscope(where: :deleted)`). Steps S01..S18 follow CONVENTIONS; one database per side, in id
order, the writing steps (S17, S18) last. Loco's typed equivalents: `#[model(default_scope = live)]`, a trait on `Query<Article>`
for the named scopes and the extension, `related(..).unscope(col)` for `all_articles`.

| step | covers |
|---|---|
| S01, S02 | default scope on `count`; `unscoped`; `unscope(where: col)`, `unscope(:where)`, `unscope(:order)` |
| S03 | default values of a new row from the default scope, `unscoped`, a named scope and `where` |
| S04, S05 | named scopes with arguments, chaining, `merge` (also a column both sides test) |
| S06 | `merge` of a joined model's scope |
| S07 to S09 | `rewhere`, `reorder`, `reverse_order`, `reselect` |
| S10 | `none`: count, load, `exists?`, merged into a relation |
| S11 | `extending` (a pagination module / trait) |
| S12, S14 | the default scope in associations (`unscope` on an association) and in joins |
| S13 | `sum`, `maximum`, `group.count`, `exists?` under the default scope |
| S15, S16 | `scoping` and `unscoped` blocks |
| S17 | `create` through the default scope; `create_with` wins over `where` |
| S18 | `update_all` and `delete_all` through the default scope |
