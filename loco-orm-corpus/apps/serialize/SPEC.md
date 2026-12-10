# serialize — serialize coders, store/store_accessor and a JSON attribute (D1924)

`profiles`: `prefs` (Hash, JSON coder), `tags` (Array, JSON coder), `notes` (Hash, YAML coder), `csv` (custom coder), `settings`
(`store` over text, JSON), `options` (`store_accessor` over a json column), `meta` (`attribute :meta, :json` over text).
Seeded rows: `seeded` (a document in every column) and `blank` (all NULL).

| step | covers |
|---|---|
| S01-S02 | `serialize type: Hash, coder: JSON`: stored document, NULL reads `{}`, `{}` is written as NULL |
| S03 | YAML coder: the loaded hash |
| S04-S05 | a custom coder: stored text, `load(nil)`, an unset attribute |
| S06 | dirty tracking of a serialized column |
| S07-S09 | `store` over text: accessors, missing keys, `color_changed?` / `color_was` / `color_change` and the saved forms |
| S10-S11 | `store_accessor` with `prefix:` / `suffix:` over a json column, per-key dirty |
| S12 | `attribute :meta, :json`: a value, NULL, the stored text |

Rust names a store key a `Key` const, so a prefix or suffix is part of the const's name, not a generated method.
