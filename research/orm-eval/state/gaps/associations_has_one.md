# Gaps, group associations_has_one

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | `query-cache-reload`: associations__has_one_associations__test_reload_association_with_query_cache | `reload` of a record or an association on a `Cached` handle is answered from the cache: a row changed past the cache reads as before and no statement is sent. Rails empties the query cache in `reload` | empty the cache in the record, association and collection `reload` | - |
