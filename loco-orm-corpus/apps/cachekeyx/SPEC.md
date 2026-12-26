# Corpus app: cachekeyx (XF, D2504)

Cov: `cache_key`, `cache_version`, `cache_key_with_version` of a record (default `usec` stamp, `cache_timestamp_format :number`, `cache_versioning`, a custom `cache_key` name) and of a collection (`Note.all`, `where`, `limit` / `offset` / `distinct` over a derived table, `joins`, `select`, an explicit timestamp column, `collection_cache_versioning`, an empty collection), and how a write or a `touch(time:)` moves them. The collection key carries the md5 of the SQL, so the SQL text itself is compared.

| id | what |
|---|---|
| CK01 | record keys: usec stamp, a versioned model, a named model Cov: S.time.precision |
| CK02 | a `touch(time:)` and an update move the keys Cov: S.time.precision |
| CK03 | collection keys: all, where, order |
| CK04 | collection keys over limit, offset, distinct, joins, select |
| CK05 | a timestamp column of choice, an empty collection Cov: S.rows.empty |
| CK06 | collection versioning |
| CK07 | the tables |
