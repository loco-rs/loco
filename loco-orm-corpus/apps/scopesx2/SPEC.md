# scopesx2 (D2601)

Scopes beyond `scopes` (D1855): a default scope that orders (`order(:position)`), scopes with default
arguments, a scope that returns nil (Rails falls back to `all`), scope chaining through an association and
across a `merge`, and the default order of a preloaded association. Tables: `authors`, `posts` (title, status,
position, price). Rails wins.

| Step | Does | Out |
|---|---|---|
| X01 | the default order on `all`, `unscoped`, `reorder`, `reverse_order` | titles per read |
| X02 | scopes with default arguments: `recent`, `recent(1)`, `cheap`, `cheap(5)` | titles |
| X03 | a scope returning nil (`by_status(nil)` is all) | titles |
| X04 | chaining through an association: `author.posts.published.cheap` | titles |
| X05 | `Author.joins(:posts).merge(Post.published)`, a subquery on the scope | author names |
| X06 | a preloaded association keeps the default order per owner | titles per author |
