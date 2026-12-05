You are Sonnet port unit H1 (associations) for Loco's new ORM (crates loco-orm, loco-orm-macros; harness loco-orm-conformance). S1 (D101) built `#[has_and_belongs_to_many]` (loco-orm/tests/s1_features.rs; guide §43) but almost no habtm rows are ported: 94 rows of manifest/ar/associations/has_and_belongs_to_many_associations_test.toml are deferred(habtm).

Do, ~90 min budget, stopping after a complete batch:
1. Port has_and_belongs_to_many_associations_test.toml rows (flip deferred(habtm) -> port where the feature now covers them; re-slug the rest to the exact missing feature, e.g. association-collection-writes, autosave, inverse-of).
2. If time remains: manifest/ar/associations/join_model_test.toml (57 port rows, untouched; N1 did not reach it).
Models in src/ar/assoc/h1.rs. Rows needing something still missing: known_gap with the right GAPS-PP slug. Small loco-orm fixes/extensions to habtm are allowed with tests.
DECISIONS entry: "## D108 — Unit H1: habtm and join-model ports".
Read: loco-orm-conformance/PORTING.md, loco-orm/tests/s1_features.rs, src/ar/assoc/s1.rs and n1.rs, DECISIONS D100, D101, D107.
