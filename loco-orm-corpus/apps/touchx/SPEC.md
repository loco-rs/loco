# touchx — touch through counter caches, `after_commit`, `no_touching` and destroy (D2208)

Fixed NOW 2026-03-01 12:00Z; rows are seeded 2026-02-01. `sites` (`pages_count`, `touched_at`) <- `pages`
(`belongs_to :site, counter_cache: :pages_count, touch: true`; `notes_count`; `edited_at`, `reviewed_at`; an
`after_commit` that touches the site's `touched_at`) <- `notes` (`belongs_to :page, counter_cache: :notes_count, touch: true`;
a page `has_many :notes, dependent: :destroy`). Every step prints its own result and the table state:
`[id, count, updated_at, other stamps]` of each site and page, `notes`.

| step | covers |
|---|---|
| U01 | a note created: its page and site touched, `notes_count` up |
| U02 | a note destroyed: counters down, both touched |
| U03 | `touch(:edited_at, :reviewed_at)` on a page: both columns and `updated_at`, the site touched |
| U04 | a page created: the counter, the touch, and the `after_commit` touching the site's `touched_at` |
| U05 | `no_touching` on pages: a note is created, the counter moves, nothing is touched Cov: S.rows.single |
| U06 | a page destroyed with its notes: counters, touches, the `after_commit` |
| U07 | a note moved to another page: both pages' counters and touches |
| U08 | `touch` on a note: the chain page, site; no counter moves |
