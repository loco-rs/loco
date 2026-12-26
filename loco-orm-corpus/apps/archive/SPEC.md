# Archive corpus app (D1841, unit XI)
Collections, authors (one without documents), documents (two without an author), reviews and labels. Steps A01..A17:
`includes` as a preload and as a join (a condition on the association's table cuts the loaded collection), `preload` keeping
whole collections, `eager_load` with a condition, an order and a limit (the limit cuts parents), `left_outer_joins`
(no match, counts that keep the zero), `joins` repeating the parent, `merge` of scopes of the same and of a joined model, of
an association relation and of scoped associations (`published_documents`, `good_reviews`), nested includes over three
associations, `strict_loading` on a query (lazy reads refused, preloads and nested preloads marked), on one record and on one
association (`has_many :documents, strict_loading: true`: the lazy read of that association is refused, nothing is marked),
`find_each` / `find_in_batches` with includes, `where.missing` / `where.associated`, `eager_load` counts, a `has_many through`.
Run: `python3 loco-orm-corpus/scripts/corpus_diff.py archive [--pg ADMIN_URL]`.
