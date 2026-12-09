# GAPS: social write steps 22-31, 36-44 (typed port, D587)

No step uses raw SQL. All 19 are typed and diff 0 against the AR side. The places where the
typed form is not the one-statement shape of the raw reference are listed below.

| step | what loco-orm lacks | what was used |
|---|---|---|
| social.40 counter_rebuild | A correlated scalar subquery in `update_all().set(col, ..)`. `Select::scalar` "reads nothing from the enclosing query" and `Correlated` has only `filter` (no `select`), so `SET followers_count = (SELECT COUNT(*) ... WHERE f.followee_id = users.id)` cannot be written. Contradicts docs/corpus-expressibility.md (social.40, commerce.45, M27). | Typed Rust-side aggregation (typed selects of follows, posts, likes) then one typed `update_all` per user and post. Same final state. |
| social.22 follow backfill | `insert_select` has no `on_conflict_ignore` (INSERT OR IGNORE ... SELECT ... ORDER BY LIMIT 20), and the repost rule needs a posts self-join (alias in a correlated subquery). | Typed select of candidates (`vis` cond), repost rule checked per row with a typed `exists`, then `insert_many(..).on_conflict_ignore()`. |
| social.37 hard_delete_user | Self-correlated update (`UPDATE posts SET replies_count = (SELECT COUNT(*) FROM posts r WHERE r.reply_to_id = posts.id ..)`). | Rust-side grouping, then `Post::counters([id]).add(..)`. |
| all bulk counter updates | `update_all` stamps `updated_at` when the column is not set; the raw UPDATE does not. | `.updated_at(Model::updated_at)` (self-assign) in the changeset, or `counters()` which never stamps. Documentation note only, not a bug. |

| social.41 trim_timelines | `delete_all` on a query carrying `with_cte` returns `Error::Unsupported` (repro: `TimelineEntry::query().with_cte(&ranked).filter(exists(..)).delete_all(&tx)`). `in_query` also takes only one column, so a row-value `(user_id, post_id) IN (...)` is not expressible. | Typed CTE select (`ranked.clone().filter(rn.gt(800)).all`), then `delete_all` per (user_id, post_id). |

Step 42 uses `insert_select` with `order_by`/`limit` on the source, no gap.

Possible loco-orm bug: the social.41 `delete_all` with a CTE is documented in querying.md §24 as usable with `with_cte` for reads only; writes with a CTE are rejected as `unsupported` (see the table row).
