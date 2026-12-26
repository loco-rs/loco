# counters — counter_cache in every shape (D1856)

Fixed NOW 2026-03-01 12:00Z. Topics (`replies_count`, custom `notes_total`, `comments_count`, managed
timestamps seeded 2026-02-01) and one photo; replies (`counter_cache`), notes (`counter_cache: :notes_total,
touch: true`), comments (`belongs_to :commentable, polymorphic: true, counter_cache: true`). Every step prints
its own result plus `[id, replies, notes, comments, touched]` for each topic and `[id, comments]` for each photo.

| step | covers |
|---|---|
| K01-K03 | create, destroy, reassign to another owner (old owner down, new up) |
| K04 | `delete_all` runs no counter callbacks Cov: S.bulk.sizes |
| K05-K06 | `replies.destroy_all`, `replies.delete(a, b)` with `dependent: :destroy` |
| K07-K08 | custom column name with `touch: true`: create and destroy |
| K09-K11 | polymorphic counter cache: create on two owner types, move between owner types, destroy |
| K12 | `reset_counters` for a plain and a polymorphic association Cov: S.rel.poly_unknown |
| K13-K15 | `update_counters` (two columns; `touch: true`), `increment_counter`/`decrement_counter` (a missing row is 0), a counter below zero |
| K16-K17 | a foreign key refusal and a rolled back transaction move no counter |
| K18 | `reset_counters` of every association of both topics |

Result: 18 steps, 0 differences on SQLite and PostgreSQL. No Loco defect found; no `EXPECTED_DIFF`.
