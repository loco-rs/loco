# Maintainer's decision criteria (2026-12-02) — supersedes earlier weighting

In scope: (1) developer experience, (2) high-level API, (3) robust and correct implementation,
(4) features, (5) performance. The ORM must be performant AND reliable: solid, no bugs.
Out of scope: compile times.

Add to your REPORT.md, every claim cited (path:line, command+output) or marked unverified:

## 13. Feature matrix vs ActiveRecord
For each: yes (cite API) / partial (say what is missing) / no.
associations: belongs_to, has_one, has_many, has_many :through, many-to-many, polymorphic, self-referential;
eager loading (nested levels); scopes / reusable query fragments; validations; callbacks/hooks;
enums; timestamps auto-set; soft delete; optimistic locking; upsert / ON CONFLICT; bulk insert;
batch iteration (find_each); pagination; aggregates (count/sum/group/having); subqueries; joins with
typed select of joined columns; raw SQL escape hatch with typed decoding; transactions with savepoints
(nested); JSON columns; UUID keys; composite keys; counter cache; dirty tracking / changed columns;
migrations with schema DSL + rollback; multiple databases; read replicas; connection pool config.

## 14. Reliability evidence
- Bug-fix volume in the last 12 months from the clone: commits whose subject matches fix|bug
  (state the exact git log command and count), and CHANGELOG "Fixed"/bug entries in that window.
- Known-correctness markers in source: `todo!`, `unimplemented!`, `panic!` reachable from public
  API, `unreachable!`, FIXME/XXX/HACK counts in the ORM crates (exact grep).
- Which databases tests run against for real (CI file), and whether behaviour is tested
  per-backend (cite).
- Any correctness bug you hit while writing the scenario/probes (silent wrong result, wrong SQL,
  panic) — with reproduction.
Do NOT browse the web or GitHub issues; use the clone only.
