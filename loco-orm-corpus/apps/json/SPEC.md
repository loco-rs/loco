# json — serializable_hash, as_json and JSON columns (D1857)

Authors, posts and comments, with NULL columns, an optional author on posts and comments, a
decimal, a boolean, a timestamp and a `json` column (`posts.meta`). PostgreSQL adds
`post_docs.doc` (jsonb). Fixed NOW 2026-03-01 12:00Z; no DB clock. Each step parses the
`to_json` text and prints the value (the diff canonicalises key order).

| step | covers |
|---|---|
| J01 | `as_json` of every post and author: NULLs, decimal, boolean, timestamp, JSON column Cov: S.null.heavy, S.dec.precision, S.json.structure |
| J02 | `only:`, `except:`, `only` beating `except` |
| J03 | `methods:` computed keys, a method over a NULL column |
| J04 | `include:` of a belongs_to and a has_many, each with its own only/except |
| J05 | nested `include:` (author -> posts -> comments) |
| J06 | nil handling: missing belongs_to `null`, empty has_many `[]`, NULL columns Cov: S.null.heavy, S.rows.empty |
| J07 | JSON column round trip: object, array, JSON null, unicode, wide integer, escapes, bare scalars; an update Cov: S.json.null, S.json.structure, S.uni.astral, S.int.bounds |
| J08 | `root:` (include_root_in_json) on a record and a list |
| J09 | a list with includes |
| J10 | `except:` on every level of an include |
| J11 | PG jsonb document write/read/serialize (`{"skipped":"postgres-only"}` on SQLite) Cov: S.json.structure |
| J12 | `methods:` inside an `include:` entry (has_many and belongs_to) |

Loco side: `Serializable` / `Spec` / `to_json_list` (`loco-orm/src/serializable.rs`).
