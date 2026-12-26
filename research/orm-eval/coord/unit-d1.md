You are Sonnet feature+port unit D1 (scoping) for Loco's new ORM (crates loco-orm, loco-orm-macros; harness loco-orm-conformance). There is no default scope: 106 rows are deferred(default-scope) and 64 deferred(unscope), mostly manifest/ar/scoping/default_scoping_test.toml (51 + 33), relations_test.toml (12 unscope), relation_scoping_test.toml (9).

Do, ~90 min budget, stopping after a complete batch:
1. Build a typed default scope: declared on the model (e.g. `#[model(default_scope = ...)]` or an `impl DefaultScope for Post { fn default_scope(q) -> q }` — you decide per D93, typed, no strings), applied by every Select/count/update_all/delete_all and association load of that model, plus `.unscoped()` and typed `.unscope(..)` that removes where/order/limit/offset/select parts (typed column or part enum, no strings). Also apply to association loads and preloads, and default values on new records where Rails does (`create_with` style values from equality where clauses) only if cheap.
2. Port default_scoping_test.toml, then the unscope rows in relations_test.toml and relation_scoping_test.toml. Re-slug rows that need something else.
Models in src/ar/assoc/d1.rs (declare `pub mod d1;` in the assoc block). Per feature: SQL snapshot + behaviour tests on both dialects (pattern loco-orm/tests/q5_features.rs), a SPEC.md line, a guide section.
DECISIONS entry: "## D109 — Unit D1: default scope and unscope".
Read: loco-orm-conformance/PORTING.md, loco-orm/tests/q5_features.rs, loco-orm/SPEC.md (query section), DECISIONS D61, D87, D93.
