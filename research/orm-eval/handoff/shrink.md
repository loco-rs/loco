# Handoff: loco-orm line shrink (F6)

Branch: `claude/orm-unit-shrink`. It merges the integration branch `claude/zen-cerf-rrf4oa` before every push.
The goal is to cut lines from `loco-orm/src`, `loco-orm-macros/src` and `loco-inflector/src` with **no behaviour change**:
expansions stay identical, the DDL golden stays identical, and kpi17 stays within noise.

F6 = `find loco-orm/src loco-orm-macros/src loco-inflector/src -name '*.rs' | xargs cat | wc -l`, measured after `cargo +1.98 fmt --all`.

## State

| SHA | What | Gate |
|---|---|---|
| 0ce6ae86 | Merge of integration 11023395; `ddl::non_finite` | all green; F6 143,759 |
| 19a73e3b | Shared filter, join and touch helpers in load, query and write | see 4ab61b89 |
| 4ab61b89 (pushed) | + restores the explicit `CollectionIds` impls; merges integration | lib 194/2 ign; loco-orm ui ok; macros 7; conformance 37 bins, 8872 passed, 0 failed; F6 143,746 |
| f03fb503 | migrate `schema.rs` / `reflect.rs` / `dump.rs` helpers (−333) | helper's worktree: lib, ui, clippy, conformance green |
| 2fb7a63b | `model.rs` / `expr.rs` / `fixtures.rs` helpers (−167) | helper's worktree: lib, clippy, conformance green |
| (this push, WIP) | merges f03fb503 + 2fb7a63b; this handoff | fmt/layers/banned ok, clippy 0; lib 194/2 ign; loco-orm ui 1; macros 7; sqlite conformance 37 bins 8872 passed 0 failed; **postgres conformance 8870 passed, 2 FAILED** (tests/transactions: `transaction_isolation__test_repeatable_read`, `transaction_isolation__test_with_transaction_isolation_level_explicit_transaction`; oracle L236 expects "jon", got "emily"); reproduced 2/2 reruns, so not flaky. Not checked whether 4ab61b89 also fails under ORM_DIALECT=postgres (pg conformance was not part of that gate). kpi17 ratios (loco/raw): sqlite 0.04/0.08/0.17/0.71/0.20/0.14, pg 0.72/0.78/0.72/1.07/0.72/0.85; no stored baseline to compare. F6 143,252 |

## First thing to do

Run `ORM_DIALECT=postgres scripts/orm/cargo.sh test -p loco-orm-conformance --test transactions transaction_isolation` on 4ab61b89. If it passes there, bisect f03fb503 / 2fb7a63b (fixtures.rs is the likeliest: the wrong row comes back).

## Unfinished WIP (not applied)

`shrink-wip-drivers-assoc-graph.patch` (next to this file) is uncommitted, **unreviewed** helper work against 1f29e016:
- `driver/sqlite.rs`, `driver/postgres.rs`, `write/assoc.rs`, `write/graph.rs`: +178 / −237.
- It was stopped mid-edit and has not been tested.
- Review it before applying. Check that it leaves `postgres.rs` `get_key` / `get_i64` untouched and that it does not reintroduce a `CollectionIds` macro.

## Targets left (line counts at handoff)

- `load.rs`: 7344. Dense; the last pass gave only about −60.
- `query.rs`: 5057.
- `write/assoc.rs`: 4061.
- `model.rs`: 3587. Mostly public trait-provided methods.
- `expr.rs`: 3544. Hot render path.
- `pg_value.rs`: 3200.
- `write/graph.rs`: 3115.
- `render/ddl.rs`: 3115. The golden must stay byte-identical.
- `driver/slots.rs`: 2655.
- `raw.rs`: 2434.
- `types.rs`: 2182.
- `fixtures.rs`: about 3040.
- `migrate/schema.rs`: 5111.

## No-touch list

- `scripts/orm/*`, `oracle/`, `TRACES.sha256`, `oracle/mappings.toml`, `manifest/reasons.toml`, `research/orm-eval/state/api-index.txt`.
- `loco-orm/src/exec.rs`, `loco-orm/src/exec/`, `loco-orm-macros/src/terminals.rs`.
- `loco-orm/src/write.rs`. The external team owns it (e27 compile-cost work).
- `query.rs` `group_parents` and the `__found` handling; `load.rs` nested `target_rows` / `joined_present` (the `load_rows_of` area); `driver/postgres.rs` `get_key` / `get_i64`.
- sqlx only under `loco-orm/src/driver/`; `unsafe` only in `loco-orm-sqlite-ffi`; no new crates.

## Lessons

- The trybuild `.stderr` files under `loco-orm/tests/ui` and `loco-orm-conformance/tests/ui` quote source text from `src/`, including impl headers and where-clauses.
  - Turning public trait impls into `macro_rules!` output changes those diagnostics. It broke `KeyComponent` (conformance ui) and `CollectionIds` (`hc_set_ids_on_belongs_to`).
  - Grep the `.stderr` files before touching any impl or signature.
- Run both `cargo.sh test -p loco-orm --test ui` and the conformance `ui` binary. They are separate suites.
- Run conformance twice: plain and with `ORM_DIALECT=postgres`.
- Run cargo only through `scripts/orm/cargo.sh`. Builds serialise on one lock, so parallel helpers in worktrees queue behind each other.
