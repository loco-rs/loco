# GAPS: social write steps 22-31, 36-44 (typed port, D587)

No step uses raw SQL. All 19 are typed and diff 0 against the AR side. The places where the
typed form is not the one-statement shape of the raw reference are listed below.

| step | what loco-orm lacks | what was used |
|---|---|---|
| social.40 counter_rebuild | A correlated scalar subquery in `update_all().set(col, ..)`. `Select::scalar` "reads nothing from the enclosing query" and `Correlated` has only `filter` (no `select`), so `SET followers_count = (SELECT COUNT(*) ... WHERE f.followee_id = users.id)` cannot be written. Contradicts docs/corpus-expressibility.md (social.40, commerce.45, M27). | Typed Rust-side aggregation (typed selects of follows, posts, likes) then one typed `update_all` per user and post. Same final state. |
| social.22 follow backfill | Closed by D924: `insert_select(..).on_conflict_ignore()` is built; the repost rule is an uncorrelated `in_query` over `posts` (the inner `posts` shadows the outer one, so `vis(a)` resolves to it). | One typed `insert_select(..).on_conflict_ignore()`, ORDER BY / LIMIT 20 in the source. |
| social.37 hard_delete_user | Self-correlated update (`UPDATE posts SET replies_count = (SELECT COUNT(*) FROM posts r WHERE r.reply_to_id = posts.id ..)`). | Rust-side grouping, then `Post::counters([id]).add(..)`. |
| all bulk counter updates | `update_all` stamps `updated_at` when the column is not set; the raw UPDATE does not. | `.updated_at(Model::updated_at)` (self-assign) in the changeset, or `counters()` which never stamps. Documentation note only, not a bug. |

| social.41 trim_timelines | Closed by D925: `delete_all` on a query with `with_cte` now renders `WITH .. DELETE FROM t WHERE ..` (not on a soft-delete model). | `TimelineEntry::query().with_cte(&ranked).filter(exists(correlated CTE rows)).delete_all`. |

Step 42 uses `insert_select` with `order_by`/`limit` on the source, no gap.
