# Attrassign corpus app (D1915, unit XE)
One table, `accounts` (name, email, nickname, bio, age, active, score, timestamps). Steps AA01..AA14 stress `assign_attributes` /
`attributes=` followed by dirty reads (`changed?`, `changes`, `name_was`, `attribute_in_database`), no-op assignments, `write_attribute` /
`[]=` / `read_attribute`, `has_attribute?`, `attribute_present?` with blank strings, `update` / `update!`, the `attributes` of a loaded
record against one read with a `select` subset, and `MissingAttributeError` (message included) on a partial select. Typed Rust forms:
a column is its marker (`Account::age`), a changeset is `row.change().age(Some(3))`. The stringly forms that have no typed counterpart
(`assign_attributes("zzz" => 1)` and its `UnknownAttributeError`, `a["age"] = "42"` casting a string, `select("x AS y")`) are not in the steps.
