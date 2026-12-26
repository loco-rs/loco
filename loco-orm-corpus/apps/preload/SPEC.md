# Preload corpus app (D1860, unit XI)
Authors, categories, posts, comments, tags and taggings (`has_many :through`), polymorphic pictures (`as: :imageable`).
Each step prints `{"v": result, "q": statements sent}`: Loco counts the statements its connection sends
(`SELECT`, `INSERT`, `UPDATE`, `DELETE`, `WITH`), the Ruby side counts `sql.active_record` notifications of the same kinds, so a
step agrees only when the data and the number of statements agree. Steps P01..P16: `includes` as a preload (2 statements),
`includes` with a condition on the association's table and `includes` + `references` as a JOIN (1), `preload`, `eager_load`,
nested hashes (`posts: { comments: :author }`), several associations at once, a polymorphic `belongs_to` (one statement per target
type), a polymorphic `has_many as:`, `has_many :through` read hop by hop (posts, taggings, tags: 3) and nested under another
include (4), a scoped association, `Preloader` over rows in hand, `strict_loading` on a relation (the mark reaches nested preloads),
by default on a model, and on one association. `strict_loading` in `n_plus_one_only` mode is not in the app (see D1860.md).
Run: `python3 loco-orm-corpus/scripts/corpus_diff.py preload [--pg ADMIN_URL]`.
