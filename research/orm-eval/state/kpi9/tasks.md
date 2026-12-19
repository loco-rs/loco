# KPI 9 tasks — "a newcomer can use it"

20 unseen tasks. Tasks 1-10 are run by CB, tasks 11-20 by CW.

## Protocol (read before running)

- The solver is a **fresh Sonnet subagent**. It may read ONLY `loco-orm/docs/guide/*.md` and the
  loco-orm API index (`research/orm-eval/state/verify/8/api-index.txt`, or a regenerated one).
  It must NOT read `loco-orm/src`, `loco-orm/tests`, `loco-orm-conformance` or `loco-orm-corpus`.
- Each task is solved in a scratch crate depending on `loco-orm` by path, SQLite in memory,
  one file `tests/task.rs` with a single `#[tokio::test]` (or `#[test]`) that creates its own schema.
  The task text states what the test must observe; the test must pass its own checks.
- Result per task: `first-try` = compiles and passes with no edit; `repair-1` = compiles and passes
  after the solver is shown the compiler/test output once and edits once; otherwise `fail`.
  For each non-first-try, record the error class (E-prefix = rustc code or runtime message
  family) and the guide section the solver should have found.
- Do not tell the solver which API to use. Tasks name behaviour only.

## Tasks

1. **Basic CRUD.** A `books` table (`title` text not null, `pages` integer). Insert three books,
   read one back by primary key, change its `pages`, delete another, and observe that exactly
   two rows remain and the changed `pages` value was saved.
2. **Presence validation.** A `users` model whose `email` must be present. Saving a user with an
   empty email fails and reports an error on `email`; saving with one succeeds.
3. **Uniqueness.** A `tags` model whose `name` is unique (validation, not just an index).
   The second insert of the same name is rejected with a readable error; a different name works.
4. **has_many / belongs_to.** `authors` have many `posts`; a post belongs to an author.
   Create an author with two posts, list the author's posts, and fetch a post's author.
5. **Eager loading.** Given three authors with posts, load all authors together with their posts
   so that reading each author's posts afterwards issues no further query (observe via the
   statement log or a counter), and the totals are right.
6. **Many-to-many through a join model.** `students` and `courses` via `enrollments`
   (with a `grade` column on the join). Enrol two students in one course, list the course's
   students, and read a grade through the join.
7. **Scopes and ordering.** A `tasks` model with `done` (bool) and `priority` (integer).
   Provide a reusable "open tasks, highest priority first" query and show it returns only
   not-done rows in the right order, limited to 2.
8. **Aggregates and grouping.** `orders` with `customer` and `amount`. Compute the total amount,
   the count, and the sum per customer, ordered by the sum descending.
9. **Transaction rollback.** Move `amount` between two `accounts` inside a transaction. When the
   second step fails on purpose, the first step must be undone; when it succeeds both are kept.
10. **Callbacks.** A `posts` model that lower-cases and trims `slug` before it is saved, and
    counts in a shared counter how many times it was created.
11. **Timestamps.** A model with managed `created_at` / `updated_at`. After insert both are set;
    after an update `updated_at` is later than before while `created_at` is unchanged
    (use the framework clock, not sleeping).
12. **Enum column.** A `tickets` model with `status` limited to `open`, `closed`, `blocked`
    stored as text. Query "closed" tickets by the enum value, and show an unknown stored value
    is reported rather than silently accepted.
13. **Upsert.** A `settings` table with unique `key`. Writing the same key twice leaves one row
    holding the second value; writing a new key adds a row.
14. **JSON column.** A `events` model with a JSON `payload`. Store a nested object, read a field
    back out of it in Rust, and filter rows by a top-level payload key.
15. **Counter cache.** `posts` belong to `blogs`, and `blogs.posts_count` is kept in step when
    posts are created and destroyed.
16. **Soft delete.** A `notes` model with nullable `deleted_at`. The default query excludes
    deleted notes, an explicit "with deleted" query includes them, and a note can be restored.
17. **Pagination.** Insert 25 `items`; fetch page 2 with page size 10 and observe items 11–20 in
    id order plus the total page count (3).
18. **Optimistic locking.** A `docs` model with a lock-version column. Two stale copies of one
    row are loaded; the first update succeeds, the second is rejected as stale.
19. **Migration.** Using the migration facilities, create a table, add a column and an index in
    a second step, and show the schema afterwards contains them; then roll the second step back.
20. **Raw SQL escape hatch.** Run a hand-written parameterised SELECT (with a bound value) over
    a `people` table and read typed values from the rows; run a hand-written UPDATE and observe
    the affected-row count.
