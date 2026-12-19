# arrayjson (D2608)

Top-level JSON keys in `where` and `order` (`json_text(meta, "kind")`: `->>` on PostgreSQL, `json_extract`
on SQLite), compared with Rails raw SQL fragments per adapter. Table `docs` (`meta` json). Seed rows cover a string
value, a number, JSON null, a missing key, an empty object, a key with a dot and a nested object.
Rails wins.

| Step | Does | Out |
|---|---|---|
| A01 | `where(kind = 'pro')` Cov: S.json.structure | ids |
| A02 | the NULL cases (missing, JSON null, number, nested) are never equal Cov: S.json.null, S.null.in_predicate | ids |
| A03 | `order(meta->>'rank')` as text (so "10" sorts before "9") Cov: S.sort.ties, S.json.structure | ids |
| A04 | a key with a dot is one key Cov: S.json.structure, S.ident.odd | ids |
| A05 | `where(kind IS NULL)` Cov: S.json.null, S.null.in_predicate | ids |
| A06 | scalars off a `json` (not jsonb) column: a number written `1e2` (doc 9) and a duplicate key (doc 10, last wins) Cov: S.json.structure, S.float.special, S.dup.values | number, text |

Reference script note: on PostgreSQL `meta` is a `json` column and `jsonb_typeof(json -> text)` does not exist, so the reference script was invalid there; run.rb casts it (`meta::jsonb`). The schema stays `t.json`, so the loco-orm json-column path is still exercised. Docs 9 and 10 were added to the seed for A06.
