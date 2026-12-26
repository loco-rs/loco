You are Sonnet feature+port unit T2 (single-table inheritance) for Loco's new ORM (crates loco-orm, loco-orm-macros; harness loco-orm-conformance). ~89 rows are deferred(sti) (inheritance_test, locking, has_many_associations, calculations, persistence, ...); DECISIONS mentions "STI as a closed enum"; GAPS-PP has an `sti` row.

Do, ~100 min budget, stopping after a complete batch:
1. Build typed STI: a base model with a discriminator column (`type` by default, configurable) and a closed set of subtypes (e.g. `#[model(sti = ...)]` + a `#[derive]`d enum, or subtype structs sharing the table). Querying a subtype adds `WHERE type IN (subtype and its descendants)`; loading the base yields the typed enum of subtypes; creating a subtype writes the discriminator; `becomes`-style conversion; associations to a subtype; unknown discriminator is a typed error, never a panic. Decide per D93; no strings, no dyn Any.
2. Port inheritance_test.toml, then the deferred(sti) rows elsewhere. Rows where STI only builds the fixture: rewrite them (PORTING rule). Missing pieces: known_gap with a GAPS slug.
Models in src/ar/assoc/t2.rs. Per feature: SQL snapshot + behaviour tests on both dialects (pattern loco-orm/tests/q5_features.rs), a SPEC.md line, guide section `## 53.`.
DECISIONS entry: "## D116 — Unit T2: single-table inheritance".
Read: loco-orm-conformance/PORTING.md, loco-orm/tests/q5_features.rs, DECISIONS D61, D87, D93 and the STI lines in DECISIONS.md.
