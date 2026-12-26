# KPI 9 trial 10 (MG): self-contained targets newcomer10_01..12

Fresh guide-only Sonnet solvers (4 parallel, 3 tasks each), 12 new tasks, each with >=3 assertions.
Topics: self-referential tree, dirty tracking, string primary key, blocking callbacks, text enum, keyset pagination, nested attributes, preloading/N+1 count, dependent destroy/restrict, controllable clock, distinct/having, locking + find_or_create.

First compile, repo unmodified: 11/12 pass with no edit (92%). Failure: 07 (E0425/E0433: `NestedMany`, `Graph` not in scope).
Class: names at the crate root but not in the prelude (guide examples hide `# use loco_orm::Graph;`).
Fix (D757): `Graph`, `NestedMany` added to the prelude; guide basics §460 note. 07 then passes unedited (12/12).
