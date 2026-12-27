# Fixtures corpus app (D1878)
Authors, posts (belonging to an author, habtm tags through `posts_tags`), tags and polymorphic comments, loaded from YAML files in `fixtures/` that both sides read: Rails with `ActiveRecord::FixtureSet.create_fixtures` (real ERB), Loco with `Fixtures` (a template hook for the two ERB shapes the files use: integer arithmetic and `ActiveRecord::FixtureSet.identify(:label)`). Posts are loaded before authors: referential integrity is off for the load. Steps F01..F15 follow CONVENTIONS; the table dump after the run compares every loaded row, timestamps included, byte for byte.

| step | covers |
|---|---|
| F01 | loading: the rows of every table, join rows included |
| F02, F14 | `identify`: the exact integers for labels (also a symbol, 200 characters, non-ASCII), range 1 to 2^30 - 2, stable |
| F03, F04 | an association label (`author: david`) becomes the foreign key; `$LABEL` in a value |
| F05 | a polymorphic label (`welcome (Post)`) writes the id and the type Cov: S.rel.poly_unknown |
| F06 | ERB tags in values, ids and foreign keys |
| F07 | `DEFAULTS` merged with `<<: *DEFAULTS`, a row overriding it, `_fixture: ignore:` dropping a template |
| F08 | `created_at` / `updated_at` filled with the load time (the corpus clock) |
| F09 | habtm labels (`tags: [rust, orm]`) become join rows Cov: S.dup.values |
| F10 | accessors by label (`authors(:david)`): one, several in the order asked |
| F11 | foreign keys: no orphan after a load that wrote posts before their authors Cov: E.violation.fk |
| F12 | loading again replaces the rows (Rails' cache is reset first) Cov: S.rows.empty |
| F13, F15 | explicit ids beside label ids; rows read back as typed values |
