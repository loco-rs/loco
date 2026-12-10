# nplusonex: strict loading, second round (D2111)

Same tables as `nplusone` (authors, books, reviews, tags; `Tag` is `strict_loading_by_default`; `Author has_many :strict_books, strict_loading: true`). Complements `nplusone` (D1907).

| step | covers |
|---|---|
| N01 | the exact text of `StrictLoadingViolationError`: belongs_to, has_many on a book and on an author, the association option |
| N02 | `reload` keeps the mark (the record stays strict, nothing preloaded survives); a plain record marked later |
| N03 | every finder of a strict relation marks its rows: first, last, find, find_by, where, limit, merge, a mark before and after a `where` |
| N04 | a strict-by-default model: every row, however read |
| N05 | a strict record reads what was preloaded; the children are strict only when marked |
| N06 | `strict_loading!(false)` and the class-level mode (n_a, below) |

Unrepresentable (`{"n_a": ..}`, Rails checking its claim first): `strict_loading!(false)` on a record and `strict_loading(false)` on a relation (strictness is a type: a plain read is the model's own finder; a by-default model has no off switch, a possible later item), a new record's mark, and `self.strict_loading_mode = :n_plus_one_only` on a model (the mode is `record.strict_loading_n_plus_one()`).
Built (N02, Rails wins): `reload` of a strict loaded record answered a plain record; it now answers a strict one with nothing preloaded (`#loaded<(StrictMark, ())>::reload`, macro).
Result: 6 steps, 0 differences on SQLite and PostgreSQL; `nplusone` still 8/8 on both.
