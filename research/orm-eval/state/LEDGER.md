# ORM ledger (append-only)

- 2026-12-02 owner approved KPIS.md; Workflow tool declined (manual batches, token-conscious). Phase 0 started.
- 2026-12-02 C0: cargo clean + removed old bench/tmp targets (free 9.3G -> ~51G); scripts/orm/{bootstrap,cargo,park,disk}.sh; probes: PG 16 ok, MySQL 8.4 docker ok, pg gem ok, Rails v8.1.4.1 fetched, lld ok.
- 2026-12-02 O2 done: scripts/orm guard and KPI scripts (12 self-tests pass); manifest generated: 10,200 rows from 427 Rails files, 6,806 in scope. D15–D18 recorded. Open: mutants.sh, eval.sh, round.sh not written yet; KPI 11 measurement missing from verify.sh; api_scan untested on real rustdoc JSON.
