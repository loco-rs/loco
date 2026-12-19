You are Sonnet feature+port unit C1 (collection proxy) for Loco's new ORM (crates loco-orm, loco-orm-macros; harness loco-orm-conformance). ~148 rows are deferred(collection-proxy) (has_many_associations_test 94, associations_test 37, belongs_to 23, habtm 8, has_one(_through) 13); GAPS-PP row `collection-proxy` describes the current position.

Do, ~100 min budget, stopping after a complete batch:
1. Build the collection operations Rails' CollectionProxy offers, typed and explicit: on `rec.assoc(Rel)` (W1's writer, D111) / `rec.related(Rel)`: `push`/`<<`-equivalent (`concat`), `build`, `create`, `delete`, `destroy`, `delete_all(dependent strategy)`, `destroy_all`, `clear`, `replace`, `ids`/`ids=`, `include?` (`contains`), `exists`, `size`/`count`/`empty`/`any`, `first_or_create`/`find_or_create_by` scoped to the owner, `find_each`/`find_in_batches`. A loaded collection is an explicit value (e.g. a `Loaded<Vec<T>>` returned by a preload / `load(&db)`) with `len`/`reset`/`reload`; no implicit lazy loading, no ambient connection. Decide per D93.
2. Port the deferred(collection-proxy) rows, has_many_associations_test first. Ruby-object-identity rows: na with a reason; missing features: known_gap with a GAPS slug.
Models in src/ar/assoc/c1.rs. Per feature: SQL snapshot + behaviour tests on both dialects (pattern loco-orm/tests/q5_features.rs), a SPEC.md line, guide section `## 52.`.
DECISIONS entry: "## D115 — Unit C1: collection operations".
Read: loco-orm-conformance/PORTING.md, loco-orm/tests/q5_features.rs, src/ar/assoc/w1.rs, DECISIONS D61, D87, D93, D111.
