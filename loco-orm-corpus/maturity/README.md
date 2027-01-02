# The maturity space
The scripts that ran whole rounds and `coverage.py` are in the Git history only.

"Mature" = every cell of a written-down space executed and passing, and rounds of new material
no longer finding defects. **Draft, unfrozen**; F provisional until G1.

| File | Holds |
|---|---|
| `taxonomy.toml` | the six axes and their values; `[omitted]`: what is deliberately outside |
| `applicability.toml` | closed reason list; which pairs of values form a cell |
| `faults.toml` | expected outcome of every operation class × failure mode × dialect |
| `round.toml` | size of one round and the stop condition as parameters |

## Axes

| Axis | Values | What a value is |
|---|---|---|
| F feature | 177 (provisional) | one public capability; carries `op` (operation class), `in` (facets it consumes), `faults`, `unsup` |
| D dialect | 2 | sqlite, postgres (MySQL dropped, D31) |
| S data shape | 57 classes, 275 members | a class of awkward data; every member must be executed |
| C context | 22 | where the operation runs: executor, nesting, isolation, concurrency, runtime |
| E failure | 33 | what goes wrong underneath, including `none` |
| A app | 10 + 2 hold-out | a corpus app; declares the F it uses, S it carries, C and E it hosts |

## Which pairs are cells

A full cross of two axes is mostly nonsense (a `uuid` shape under a `limit` clause). Each
axis pair has a mode, set in `applicability.toml [pairs]`:

- **cross**: every pair, minus `[[exclude]]` rules (F×D, F×C, D×S, D×C, D×E, D×A, C×E).
- **facet**: F×S is a cell when the feature consumes a facet the shape has (`F.in ∩ S.facets`).
- **declared**: the pair is a cell only where an `[[allow]]` rule or the value itself says so
  (F×E from `F.faults` and `E.op`; S×C, S×E; C×A, E×A from the app's lists).
- **uses / carrier**: F×A and S×A come from each app's SPEC (`uses`, `has`).

Every pair that is not a cell has exactly one reason from the closed list of six. A feature
a dialect lacks is NOT excluded: the cell exists and its expected outcome is
`Error::Unsupported` (9 such cells); it drops out of the 3-way level only.

## Coverage levels (KPI 12)

| Level | Cells | Target |
|---|---|---|
| 1-way | 303 values (and all 275 S members) | 100% executed and passing |
| 2-way | 7,650 applicable of 27,755 (578 of them wait for the hold-outs) | 100% |
| 3-way, designated F×D×S only | the count that `tools/count.py` prints | 100% |

F×D×S is the one triple enumerated: a type or clause, on one database, with one awkward
value is where ORMs break. Other triples are sampled by the generators, without a target.

A cell is **covered** only by an execution trace (D12): a run emits the tags it actually
exercised and `coverage.py` joins them to the expanded cell list; a tag in a test name does
not count. A cell is **passing** when every run that hit it passed. Counts above come from
expanding the rules and change whenever a value is added.

## Faults

`faults.toml` has 228 rows (operation class × E × dialect), 16 cancellation rows and one
extra. Each row fixes the allowed error variants, the required `is_retryable()`, whether Ok
is acceptable, and the database state afterwards. `outcome_unknown` rows are never retryable.

## A round and the stop condition

A round runs, at the frozen size in `round.toml`: corpus diff on all apps with new seeds;
the query generator; the full fault matrix plus random schedules; the edge matrix (the
3-way cells); one novelty item (a new app, or a "what are we not looking at" review); fixes
with regression tests; then the curve is appended.

Gate G-M opens when all hold: three consecutive rounds with no S1/S2 defect and at most one
S3; each had its novelty item and one was a new app; KPI 12 at 100% on the current taxonomy
version; both hold-outs pass; planted defects are caught (>= 90% of mutants, 30 of 30
patches); the Lincoln-Petersen estimate of hidden defects is below 1.

## Growth and checking

The taxonomy only grows: a defect whose cause has no cell adds a value first, then a test.
Removing a value or adding an exclusion needs a decision entry. `[omitted]` lists 20 things
the space does not claim, each with its boundary.

All four parse with Python `tomllib`. `coverage.py` must reject: an unknown value in a rule,
an exclusion without a listed reason, an S class without members, an E or C value hosted by
no app, and a `faults.toml` row whose variant is not in `[variants]`.
