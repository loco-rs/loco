# Corpus app: touch (XF, D1874)

Cov: `belongs_to touch: true` and `touch: :column` cascading through two levels (comment, post, author; post, editor), `touch_later` coalesced in a transaction and dropped by a rollback, `no_touching` (per model and global), `touch(time:)` and touch with extra columns, `record_timestamps` on `insert_all` / `upsert_all` and `record_timestamps = false` on a model, `cache_key` / `cache_version` / `cache_key_with_version`, and `updated_at` untouched by a no-op save. `NOW` = 2026-12-10T12:00:00Z; a step that moves the clock runs on a second connection (Ruby: `Time.now` stubbed). Statement hooks give the UPDATE column lists and the number of UPDATE statements.

| id | what |
|---|---|
| TC01 | create a comment: post and author touched (two levels) |
| TC02 | `touch: :edited_at`: the named column and `updated_at` |
| TC03 | update that changes, no-op save, destroy: which parents move |
| TC04 | `touch(time:)`, touch with an extra column |
| TC05 | `touch_later` coalesced in a transaction Cov: C.tx |
| TC06 | `touch_later` rolled back with its savepoint Cov: C.savepoint.d1, C.tx.failed |
| TC07 | `no_touching` on a model and global |
| TC08 | `record_timestamps` on `insert_all` / `upsert_all` Cov: S.bulk.sizes |
| TC09 | `record_timestamps = false` on a model |
| TC10 | `cache_key`, `cache_version`, `cache_key_with_version` |
| TC11 | `update_all` and `updated_at` |
| TC12 | the tables |
