# scopesx3: scopes, second helping (D2112)

(Named `scopesx3`: `scopesx2` is XG's D2601.) `authors`, `posts` (two default scopes: `where(archived: false)` then `order(:id)`; status, views) and `comments` (`approved`); `Author has_many :comments, through: :posts` and `:approved_comments` (a scope on the through). Rails 8.1 against loco-orm; scopes returning nil, chains across associations and `all_queries` are in `scopesx2`, `scopes` and `scopingx`.

| step | covers |
|---|---|
| V01 | two default scopes apply in the order written; `order` after a default order, `reorder`, `unscope(where:)` / `unscope(:order)`, `unscoped` |
| V02 | merge of scopes that name the same column: equality, range, an other column, a mixed `where`, `where.not`, `IN` lists, `or`, the reverse order |
| V03 | `unscoped { .. }` (a query value here) and an association read inside the block (`related_unscoped`), nested, and after |
| V04 | has_many through: the source's default scope applies (comments of an archived post are not in), a scope on the through, a filter, counts, a join, a merge of the joined model's scope |

Unrepresentable: none. `unscoped { .. }` is `Model::unscoped()` as a value.
Result: 4 steps, 0 differences on SQLite and PostgreSQL. No library change was needed.
