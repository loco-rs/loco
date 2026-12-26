# Findcreate corpus app (D1893, unit XE)
Users (a unique index on `email`, no model validation), tags (`presence` and `unique` validations plus a unique index on `name`) and notes
(no uniqueness at all). Steps FC01..FC16 stress `find_or_create_by` / `!`, `create_or_find_by` (the INSERT-first path and its unique-violation
retry, with an existing row, with a model uniqueness validation, inside a transaction), `find_or_initialize_by`, `first_or_initialize` /
`first_or_create` over scopes, `exists?` / `any?` / `none?` / `one?` / `many?` on unloaded and loaded relations, and `sole` / `find_sole_by`
(`SoleRecordExceeded`, `RecordNotFound`). Every step also prints the verbs of the statements it sent (SELECT/INSERT/UPDATE/DELETE, in order).
