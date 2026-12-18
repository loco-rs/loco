# dependentx2 — `dependent:` with the statements it sends, the error texts, `has_one`, `through` and polymorphic (D2210)

`dependentx` (D1940) covers each kind on a `has_many`, a `has_one` destroy, a `through` destroy and a `belongs_to` dependent by the
callbacks it runs. This app compares the writes each kind sends, in order (`DELETE`/`UPDATE` and the table), the exact error texts,
and the shapes it does not. A person has posts (`:destroy`, each with polymorphic comments `:destroy`), notes (`:delete_all`), tags
(`:nullify`), locks (`:restrict_with_exception`), guards (`:restrict_with_error`), a profile (`:destroy`), an avatar (`:delete`), a
badge (`:nullify`), a seal (`:restrict_with_exception`), a stamp (`:restrict_with_error`), and groups through memberships
(`:delete_all`). Photos have comments (`:delete_all`).

| step | covers |
|---|---|
| Z01 | destroy a person: the writes in order (comments of each post, posts, notes, tags, profile, avatar, badge), the rows left Cov: S.rel.fanout, S.rel.poly_unknown |
| Z02-Z03 | `restrict_with_exception` / `restrict_with_error` on a `has_many`: the error text, nothing written |
| Z04-Z05 | the same on a `has_one` |
| Z06 | `has_many through, dependent: :delete_all`: the join rows go, the groups stay |
| Z07 | a polymorphic `has_many` with `:destroy` (a post) and `:delete_all` (a photo): only its own comments go Cov: S.rel.poly_unknown |
| Z08 | a destroying relation declared before a restricting one: it runs first and the rollback takes it back Cov: C.tx, C.tx.failed |
