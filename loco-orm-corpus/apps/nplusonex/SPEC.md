# nplusonex: strict loading, second round (D2111)

Same tables as `nplusone` (authors, books, reviews, tags; `Tag` is `strict_loading_by_default`; `Author has_many :strict_books, strict_loading: true`). Complements `nplusone` (D1907).

| step | covers |
|---|---|
| N01 | the exact text of `StrictLoadingViolationError`: belongs_to, has_many on a book and on an author, the association option |
| N02 | `reload` keeps the mark (the record stays strict, nothing preloaded survives); a plain record marked later |
| N03 | every finder of a strict relation marks its rows: first, last, find, find_by, where, limit, merge, a mark before and after a `where` Cov: S.rel.fanout |
| N04 | a strict-by-default model: every row, however read |
| N05 | a strict record reads what was preloaded; the children are strict only when marked Cov: S.rel.fanout |
| N06 | `strict_loading!(false)` on a record, `strict_loading(false)` on a relation, the class-level `n_plus_one_only` mode (D2114) |

Unrepresentable (`{"n_a": ..}`, Rails checking its claim first): a new record's mark (N04). The off switch and the class-level mode are built (D2114, `Mentor` over `authors`).
Built (N02, Rails wins): `reload` of a strict loaded record answered a plain record; it now answers a strict one with nothing preloaded (`#loaded<(StrictMark, ())>::reload`, macro).
Result: 6 steps, 0 differences on SQLite and PostgreSQL; `nplusone` still 8/8 on both.
