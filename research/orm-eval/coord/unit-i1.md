You are Sonnet feature+port unit I1 (associations) for Loco's new ORM (crates loco-orm, loco-orm-macros; harness loco-orm-conformance). There is no inverse_of: 106 rows are deferred(inverse-of), 82 in manifest/ar/associations/inverse_associations_test.toml.

Context: implicit lazy loading is owner-excluded, so associations are loaded explicitly (preload / load). inverse_of in this ORM means: when children are loaded through a parent (preload, explicit load, building a child from the parent), each child's belongs_to slot is filled with the parent already in memory (and the reverse for has_one/belongs_to), without a query; Rails' automatic inverse detection maps to a typed declaration or derivation you choose (D93: you decide, typed, no strings, no dyn Any). Identity-sharing semantics (same object mutated) may need Rc/Arc or may be n/a in Rust — rule on it in your D-entry and mark rows that depend on object identity na with the right reason only if reasons.toml already has a fitting reason (do NOT edit reasons.toml); otherwise known_gap.

Do, ~90 min budget, stopping after a complete batch:
1. Build inverse_of for belongs_to/has_one/has_many (and through where trivial), with SQL snapshot (asserting no extra query) + behaviour tests on both dialects (pattern loco-orm/tests/q5_features.rs), a SPEC.md line, a guide section.
2. Port inverse_associations_test.toml rows, then the inverse-of rows in has_many_associations_test.toml / associations_test.toml / belongs_to_associations_test.toml.
Models in src/ar/assoc/i1.rs.
DECISIONS entry: "## D110 — Unit I1: inverse_of".
Read: loco-orm-conformance/PORTING.md, loco-orm/SPEC.md (associations, preload), src/ar/assoc/f1.rs, DECISIONS D61, D93, D100.
