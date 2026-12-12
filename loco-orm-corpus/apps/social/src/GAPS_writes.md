# GAPS: social write steps 22-31, 36-44 (typed port, D587)

No step uses raw SQL. All 19 are typed and diff 0 against the AR side. The places where the
typed form is not the one-statement shape of the raw reference are listed below.

| step | what loco-orm lacks | what was used |
|---|---|---|
| social.40 counter_rebuild | CLOSED for users (followers/following/posts) and post likes: D947 `Correlated::scalar` in `update_all`. Post replies/reposts count `posts` against itself, which cannot be correlated (D926). | Replies/reposts: typed Rust tally then per-row `update_all`. Same final state. |
| social.22 follow backfill | Closed by D924: `insert_select(..).on_conflict_ignore()` is built; the repost rule is an uncorrelated `in_query` over `posts` (the inner `posts` shadows the outer one, so `vis(a)` resolves to it). | One typed `insert_select(..).on_conflict_ignore()`, ORDER BY / LIMIT 20 in the source. |
| social.37 hard_delete_user | Hashtag uses and author post counts: CLOSED (D947 scalar). Reply/repost decrements on `posts` are self-correlated (D926). | Replies/reposts: Rust tally then `Post::counters([id]).add(..)`. |
| all bulk counter updates | `update_all` stamps `updated_at` when the column is not set; the raw UPDATE does not. | `.updated_at(Model::updated_at)` (self-assign) in the changeset, or `counters()` which never stamps. Documentation note only, not a bug. |

| social.41 trim_timelines | Closed by D925: `delete_all` on a query with `with_cte` now renders `WITH .. DELETE FROM t WHERE ..` (not on a soft-delete model). | `TimelineEntry::query().with_cte(&ranked).filter(exists(correlated CTE rows)).delete_all`. |

Step 42 uses `insert_select` with `order_by`/`limit` on the source, no gap.
