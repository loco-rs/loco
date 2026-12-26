# Gaps of the plain ports read again

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| querying | relation__or__test_too_many_or | `or-chain-stack-overflow`, PostgreSQL: 1001 queries joined one after the other with `or` (`paragraphs.inject(&:or)`) nest the condition 1001 deep, and the process aborts with a stack overflow on a 2 MB thread; Rails counts the 1001 rows | none: keep the terms of an `or` chain in one flat list | - |
