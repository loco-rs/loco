# newsroom — news/publishing workload with full-text search (KPI 16 maturity round)

Written from the Loco ORM guide alone (basics, querying, migrations); the only code read besides
the guide was the corpus conventions. Domain not in the corpus before: sections, authors,
articles with a status lifecycle, JSON-diff revisions, taggings, full-text search.

Tables: sections, authors, articles (status check `draft|scheduled|published|archived`,
`publish_at`/`published_at`, `revision_no`, index `(status, publish_at)`), revisions
(`diff` json, `unique(article_id, number)`), tags, taggings (PK `(article_id, tag_id)`).
PostgreSQL only: `articles.search_vector tsvector GENERATED ALWAYS AS (...) STORED` plus a GIN
index, created in `s.on(Dialect::Postgres, ..)`. The column is not mapped by any model. Fixed NOW
2026-03-01 12:00Z.

| step | covers |
|---|---|
| N01 | join + `group_by` + `count`, zero-filled per section |
| N02 | scheduled publish filter: `publish_at.le(now)`, inclusive at NOW |
| N03 | front page: join, typed tuple select, `desc().nulls_last()`, `limit` |
| N04, N05 | tag cloud: joins, `group_by`, `having`, counts; weight bucketing app-side |
| N06 | per-author counts, `having` |
| N07 | `paginate` (middle page, past the end) |
| N08–N10 | search: single term, two terms (AND), phrase, no hit |
| N11 | revision history read |
| N12 | `text_at(&["status","to"])` on `Json` (both dialects); `contains(Json(..))` (`@>`, PG; `Unsupported` on SQLite) |
| N13 | unique, check and foreign-key errors |
| N14 | edit in a transaction: JSON diff computed app-side, revision row, `revision_no` bump; second run is a no-op |
| N15 | search after the edit |
| N16 | scheduled publish: `.change().status(..).published_at(Article::publish_at).update_all(tx)`, run twice |
| N17 | front page and cloud after the publish run |

Search: on PostgreSQL the ranked query is `websearch_to_tsquery` + `ts_rank` + `@@` over the
generated vector (rank printed with `to_char(.., 'FM0.0000')`); on SQLite it is a typed `ilike`
fallback, every term in title or body, ordered by id. The two return different rank fields by
design (PG `[id, rank]`, SQLite `[id]`), so each side is compared with ActiveRecord on its own
dialect.

## Gaps

- **G1** (N08–N10, N15, PG): no typed full-text match or rank. `Tsvector` is a value type and
  `t.tsvector(..)`/`.using("gin")` exist, but there is no `to_tsquery`, `ts_rank` or `@@`
  expression, so the PG search is `raw::query`. These steps count as `deferred(typed full-text
  match/rank)` on PG, not agree.
