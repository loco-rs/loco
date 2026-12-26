# G2 audit: KPI 3 for arel and migrations (D67 per-area measure)

- **Sample:** seed 71; `k = max(30, ceil(0.1 n))` per area, untriaged rows excluded. That gives 167 rows: arel 71, migrations 96. Statuses are in `G2-audit-sample.txt`. The auditor (Opus, context-free) saw only id and source and judged blind: `G2-audit-blind.tsv`.
- **Raw disagreement:** 22 rows, 13.2%: arel 10, migrations 12. Without the auditor's borderline calls it is 9 rows, 5.4%.
- **Settled by the coordinator** against D66/D67 and the SPEC. The manifest was wrong on 7 rows, which are fixed with the tag `g2a:was:`:
  - `is(Option)` covers IS [NOT] DISTINCT FROM: 2 arel rows, deferred -> port (SPEC §3.2 `is`);
  - `ilike` exists: 1 arel row, na(R12) -> port;
  - a write on a view: compile-fail (D66.4);
  - `timestamps` on a bulk change_table asserts column shape, not bulk semantics: port (D66.2);
  - `send`/`respond_to`: na(R09);
  - a legacy (<= 6.0) compatibility index name: na(R16).
- **The manifest stands on the other 15:**
  - 5 infinite-range node trees are port: the SQL is the behaviour (D67.2);
  - 2 are na either way, differing only in the reason (R12/R03);
  - 8 are borderline calls where the recorded status is defensible.
- **Settled disagreement: 7/167 = 4.2%** (arel 3/71 = 4.2%, migrations 4/96 = 4.2%). KPI 3 target <= 5%: **met** for both areas.
- **Rule gaps the auditor raised:**
  - (a) a test whose subject is "one statement" is a query count: harness work per D66.1, so port;
  - (b) over-long identifiers: SPEC is silent, so record slug `identifier-length-check` in SPEC-CAPS. The row stays port, since Loco should raise the database's error;
  - (c) the vendor path in the oracle README is stale: tests live in `scratchpad/ext/rails-8.1.4.1`. To be fixed by the harness unit.
