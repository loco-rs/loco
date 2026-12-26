# Gaps, group callbacks

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| callbacks | `before-commit-record-in-hand` (reopened; D395 read the title from a new find): transaction_callbacks__test_before_commit_update_in_same_transaction | a `before_commit_in` hook that updates its own row works on a copy: the record `create` / `update` returns keeps the old value while the database has the new one, without an error. Rails' record has the new value | the write returns the row as the hook left it, or the hook takes `&mut self` | §12.16 |
