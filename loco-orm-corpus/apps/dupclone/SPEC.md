# dupclone: dup, clone and becomes (D1916)

Fixed NOW 2026-03-01 12:00Z (`travel_to` / `FixedClock`). `articles` (STI on `kind`: `Article`, `FeaturedArticle`; `slug` unique; `lock_version`; managed timestamps seeded 2026-02-01) and `comments`.
Rails: `dup`, `clone`, `becomes`, `becomes!`, an `initialize_dup` hook that copies the slug and title. Loco: `Model::new_from(&record)` (a create shape), `Clone`, `becomes`, `becomes_as`, `becomes_as_changes`, and a plain function for the hook.

| step | covers |
|---|---|
| D01 | `dup`: no id, timestamps nil, lock version 0, the rest copied, not equal to the original Cov: S.null.heavy |
| D02 | `clone`: same id, persisted, equal to the original |
| D03 | a clone shares its attributes with the original (n_a, below) |
| D04 | a dup of a record with unsaved changes holds them and is dirty against the column defaults |
| D05 | `initialize_dup` |
| D06 | saving a dup: the unique slug refuses the plain dup (`taken`), the hooked dup saves with a new id, `created_at` = NOW, lock 0; comments are not copied Cov: E.violation.unique |
| D07 | an STI record dups as its own class and keeps its kind |
| D08 | `becomes`, `becomes!` and its `kind_change`; saved |
| D09 | a dup of a destroyed record and of a dup |

Unrepresentable under the type state (both sides print `{"n_a": ..}`, Rails checking its own claim first):
- **D03 clone aliasing.** `clone` shares the attribute hash, so a change through the clone shows on the original. A Rust record is a value; `Clone` copies.
- **D08 `becomes` shares attributes**, same reason.
- **D08 `becomes` from a row with no kind to a `FeaturedArticle`**: its `kind` is a `Kind`, never NULL, so the conversion is an error.
- The dup of a record that has unsaved changes is a changeset's values put in a create shape (a record never holds pending changes); D04 prints what Rails shows for that dup.
- D01 `new_record`, `persisted` and `equal` of a dup, and D09's dup states, are types (a create shape has no id and cannot be compared with a record).
Built: a required column of a `new_from` copy (or one set twice) takes a new value (`new_from(&a).title("x")` did not exist: the setter was only on the unset column); a `#[lock_version]` model starts at version 0 in `new()` and `column_defaults()`
(Rails `column_defaults`); `becomes_as_changes` works from a row whose discriminator is NULL (the stored NULL is kept for `attribute_change`).
Result: 9 steps, 0 differences on SQLite and PostgreSQL.
