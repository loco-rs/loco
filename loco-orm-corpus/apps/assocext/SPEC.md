# assocext (D1927)

Association extensions and association scopes. Tables: `authors` (name, threshold), `posts`
(author_id, title, status, views). Rails wins.

| Step | Does | Out |
|---|---|---|
| A01 | extension methods of `has_many :posts` (block methods): `recent(2)`, `by_status`, `titles`, per author | `{ann, bob, cy}` |
| A02 | `proxy_association.owner` inside an extension | `{owner_names}` |
| A03 | instance-dependent scope `->(author) { where("views > ?", author.threshold) }`: counts per author, the relation's SQL Cov: S.rel.fanout | `{counts, sql}` |
| A04 | collection methods on a scoped association (`published_posts`): count, size, exists?, first, where().count, pluck | `{...}` |
| A05 | build and create through a scoped association (hash scope fills the attribute) Cov: S.rows.empty | `{built, created}` |
| A06 | `extending(Mod)` on a relation of the collection, chained with where | `{counts}` |
