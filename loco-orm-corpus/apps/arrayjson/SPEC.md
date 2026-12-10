# arrayjson (D1952)

Top-level JSON keys in `where` and `order` (`json_text(meta, "kind")`: `->>` on PostgreSQL, `json_extract`
on SQLite), compared with Rails raw SQL fragments per adapter. Table `docs` (`meta` json). Seed rows cover a string
value, a number, JSON null, a missing key, an empty object, a key with a dot and a nested object.
Rails wins.

| Step | Does | Out |
|---|---|---|
| A01 | `where(kind = 'pro')` | ids |
| A02 | the NULL cases (missing, JSON null, number, nested) are never equal | ids |
| A03 | `order(meta->>'rank')` as text (so "10" sorts before "9") | ids |
| A04 | a key with a dot is one key | ids |
| A05 | `where(kind IS NULL)` | ids |
