# ORM ledger (append-only)

- 2026-12-02 owner approved KPIS.md; Workflow tool declined (manual batches, token-conscious). Phase 0 started.
- 2026-12-02 C0: cargo clean + removed old bench/tmp targets (free 9.3G -> ~51G); scripts/orm/{bootstrap,cargo,park,disk}.sh; probes: PG 16 ok, MySQL 8.4 docker ok, pg gem ok, Rails v8.1.4.1 fetched, lld ok.
- 2026-12-02 O2 done: scripts/orm guard and KPI scripts (12 self-tests pass); manifest generated: 10,200 rows from 427 Rails files, 6,806 in scope. D15–D18 recorded. Open: mutants.sh, eval.sh, round.sh not written yet; KPI 11 measurement missing from verify.sh; api_scan untested on real rustdoc JSON.
- 2026-12-02 M-F1 done: maturity taxonomy v1 draft (F 177 provisional, D 3, S 57 classes/280 members, C 22, E 34, A 12); 7,960 applicable 2-way cells; 6,225 designated 3-way; faults.toml 371 rows. D19–D24 recorded. Open: faults.toml outcomes unconfirmed against live servers (M-O4); several limits marked UNVERIFIED.
- 2026-12-02 M-O1b done: SPEC.md + invariants.sql for jobs (7 tables, 44 steps), legacy (13 + view, 43), ledger (9, 43), booking (10, 43), messaging (10, 43). D25–D29 recorded. Invariants not yet run against any database.
- 2026-12-02 M-O1a done: SPEC.md + invariants.sql for saas (11 tables, 46 steps), commerce (12, 45), cms (10, 45), social (11, 45), analytics (10, 49). D30 recorded (harmonise corpus formats). Spawned Fable F1 (SPEC.md + guide chapters) and Sonnet M-S1 (corpus harmonisation).
- 2026-12-02 owner asked for per-phase progress and measured wall-clock estimates on the status page; timing data recorded in STATE.json.
- 2026-12-02 owner dropped MySQL (D31). KPIS.md amended. F1, M-S1, O1 notified. Spawned Sonnet M-S2 to remove MySQL from maturity files and scripts.
- 2026-12-02 O1 done: Rails oracle recorded. Arel 59 files/772 tests/480 SQL compiles. AR SQLite 6,205 tests, 15,336 assertions; Postgres 6,386 tests, 15,923 assertions; 138 files each; traces 73M; TRACES.sha256 487 files OK. MySQL stopped at 89/138 (unused, D31). D32 recorded. MySQL container stopped.
- 2026-12-02 M-S2 done: MySQL removed from maturity space and scripts. 1-way 305→303, 2-way applicable 7,960→7,650, 3-way 6,225→4,140, faults 371→228. All self-tests pass.
