You are Sonnet port unit J1 (associations) for Loco's new ORM (crates loco-orm, loco-orm-macros; harness loco-orm-conformance). manifest/ar/associations/join_model_test.toml has 57 port rows with nothing ported (N1 D107 and H1 D108 did not reach it). It is mostly polymorphic has_many :through (taggings/tags/posts/authors), which A1/T1/S1/N1 built (polymorphic, source_type, nested through, through dependent).

Do, ~75 min budget, stopping after a complete batch:
1. Port join_model_test.toml rows, reusing models in src/ar/assoc/{f1,f2,f3,s1,n1,h1}.rs and src/ar.rs; new models in your own file src/ar/assoc/j1.rs. Rows needing something missing: known_gap with the right GAPS-PP slug (or re-slug deferred rows to the exact missing feature). Small loco-orm fixes allowed with a test.
DECISIONS entry: "## D112 — Unit J1: join_model ports".
Read: loco-orm-conformance/PORTING.md, src/ar/assoc/n1.rs and s1.rs, DECISIONS D101, D107, D108.
