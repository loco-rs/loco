# KPI 9 results — CB, tasks 1-10

Solvers: 10 fresh Sonnet subagents, guide + api-index only, nothing compiled by the solver.
Base for the run: 880d04871 (guide/src before the fixes below). Files: `~/kpi9/tests/tNN.rs` (scratch crate over `loco-orm` by path).

| # | task | first try | error class | guide section it should have found |
|---|---|---|---|---|
| 1 | basic CRUD | FAIL | E0433 `raw` not in scope | querying §20 (import line hidden in the doc example) |
| 2 | presence validation | pass | | |
| 3 | uniqueness | FAIL | E0433 `raw` not in scope | querying §20 |
| 4 | has_many/belongs_to | pass | | |
| 5 | eager loading | pass | | |
| 6 | many-to-many through | FAIL | E0277/E0599 `through` source `cours` | inflector: `courses` singularized to `cours` |
| 7 | scopes/ordering | pass | | |
| 8 | aggregates | pass | | |
| 9 | transaction rollback | pass | | |
| 10 | callbacks | pass | | |

First-try compile+pass: **7/10**.

After the two source fixes (no solver edit was needed, the same files compile and pass): **10/10**.
Strict "pass-after-one-repair" counted as the solver editing once: the two `raw` failures are a one-line `use loco_orm::raw;`
(repair-1 would pass); t06 needs a solver rename of the relation (`source = enrolment`) or the inflector fix, so repair-1 is likely but unproved.

## Failure classes

1. **`raw` is not in the prelude** (t01, t03; 2/3 failures). Guide examples hide `use loco_orm::{prelude::*, raw, ..}` behind `#`. Fixed by MG's `pub use crate::raw;` in the prelude (merged from orm-unit-mg, 3667680c3). Dup-check found it already built; I did not rebuild it.
2. **Inflector: `courses` -> `cours`** (t06). `has_many ... through` derives the join model's `source` relation as the singular of the relation name. The singularizer treated every `ses` as `s`, so `courses`, `houses`, `responses`, `purchases` all broke. Fixed in `loco-orm-macros/src/lib.rs` `singular()` (Rails rules: `x/ch/ss/sh/alias/status/bus` + `es`, otherwise drop `s`). Unit test `singular_follows_the_rails_inflector`.
