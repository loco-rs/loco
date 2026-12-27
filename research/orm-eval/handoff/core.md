# Handoff: loco-orm core (scope, transactions, isolation ports)

Branch: `claude/orm-unit-core`. Integration branch: `claude/zen-cerf-rrf4oa`
(the branch already contains integration at `dd8dbef8c`; merge only, never rebase).

## State

| SHA | What | Verified |
|---|---|---|
| `b8eb8ee72` | Review bugs 1–6 and 8, each with a regression test in `loco-orm/tests/suite_l/scope_joins.rs` | clippy, full loco-orm suite, suite_l on sqlite and pg |
| `4bb92f911` | One task-local per `.on(..)` (`TaskScope { exec, caller }` in `exec.rs`); fixes the guide doctests that hit "queries overflow the depth limit" | 591 guide doctests, full loco-orm suite, suite_l sqlite + pg, loco-rs `db::scope_tests` on pg (14) |
| `716a1372c` | Isolation ports: Rails' `Tag2` / `Dog` run on a real second pool (`Cx::second_pool`) per the D3822 ruling | **Did not compile** (see `bd092c566`) |
| `07a486af4` | merge of integration `dd8dbef8c` | as above |
| `bd092c566` | Fix for `716a1372c`: the both-pools `L298` sum was in the implicit test; moved to `explicit_transaction` | **Not yet run.** Conformance clippy, the pg transactions binary and the 20× loop were stopped at handoff |
| `3808d6a12` | **WIP, never compiled**: items 7, 9, 11 and the `marks` dead_code allow, plus two new scope_joins tests | nothing |

Gate summary at `07a486af4` (before `bd092c566`): clippy all-targets = 0, full loco-orm
test = 0, suite_l pg = 0, loco-rs scope tests pg = 0. The conformance crate was **not**
in that gate, which is why `716a1372c` went out broken.

## Next steps, in order

1. Verify `bd092c566` on Postgres (owed to the coordinator, "post the isolation-fix SHA
   when pg is green"):
   ```sh
   pg_ctlcluster 16 main restart
   export ORM_DIALECT=postgres ORM_PG_URL=postgres://orm:orm@localhost/orm_test
   bash scripts/orm/cargo.sh clippy -j2 -p loco-orm-conformance --all-features --tests -- -D warnings
   bash scripts/orm/cargo.sh test -j2 -p loco-orm-conformance --all-features --test transactions -- --test-threads=1
   # then `transaction_isolation::` 20× in a loop; any failure is a flake to chase
   ```
   If `L298` in `explicit_transaction` differs from the oracle, the count is what changed:
   Dog's BEGIN now lands in `dog_events`, so the test sums both recorders.
2. Finish `3808d6a12` (WIP): build, `clippy --all-targets -D warnings` with all features
   **and** with postgres-only features (the `marks` warning only shows there), fmt,
   `scope_joins` on sqlite and pg, then the full suite. Then squash or follow up with a
   normal commit. Items:
   - **7** the prelude `transaction()` block gets only `&Current`; give it Transaction's
     surface (`after_commit`/`after_rollback`/`set_rollback_only`, `requires_new`,
     `transaction_with`, `with_lock`). Draft adds `pub(crate) async fn enter(tx, prevent, f)`
     in `exec.rs`, built on `enter_scope`.
   - **9** a savepoint view mints its own `transaction_uuid`; it should share its block's
     (draft: the block holds an `Arc<OnceLock<String>>`).
   - **11** a `Current` kept past its block fails commit with `Configuration` *after*
     `before_commit` ran; check `strong_count` first.
   - `slots.rs` `marks`: `#[cfg_attr(not(feature = "sqlite"), allow(dead_code))]`.
   - Tests: `blocks_keep_their_identity`, `prelude_block_has_a_transactions_surface`.
3. Savepoint-count rows (approved as mappings: Rails 3 = SAVEPOINT+stmt+RELEASE, loco 1
   by P9): dirty L373/L392, locking L409/L417/L466/L474, hmt delete L420. **Before**
   mapping, run hmt replace L674 (Rails 4, ours 3?) and nested_through preload L65/L317
   (5 vs 4). If those are real divergences, fix the library instead of mapping. The
   mappings go in their own commit with a D row in `DECISIONS.md` and
   `state/decisions/D<n>.md` (mappings.toml is protected; ask the coordinator).
   Red tests for these are at `9f7ed159` (hmt + nested_through) and `c42524af`
   (dirty + locking).
4. Approved, lower priority:
   - `Db::sync_scope<R>(&self, f: impl FnOnce() -> R) -> R` next to `Db::scope`; build the
     `TaskScope` by keeping the current caller and setting `exec`.
   - `Current::savepoint(name)` so the cache/session store in loco-rs stops issuing raw
     `SAVEPOINT`.
5. Older open items: dup E0277 at `.on`, fixtures E0283, recheck `kpi12_lock_pg` once
   (timing-only → hand to the pg rows owner), and once `Record::valid()` turns async add a
   line near `callbacks-and-validations.md:540` pointing at `valid_without_queries()`.

## Known traps

- **Gate the conformance crate too.** `scripts/orm/cargo.sh` with `-p loco-orm` does not
  build `loco-orm-conformance`; a change to a conformance test needs its own clippy + test.
- **Task-local depth.** Every `.on(..)` wraps one `TaskLocalFuture`. A second task-local
  per scope overflows rustc's query depth in the guide doctests. Add fields to
  `TaskScope`, not new task-locals.
- **Join rule (D3822) is deliberate.** `.on(&db)` / `db.transaction` inside an open block
  on the same pool (`Arc::ptr_eq` of the inner) joins, as Active Record does.
  `with_default_isolation` handles are views of the same pool. To get a separate
  connection in a test, use `Cx::second_pool()` (pg) or `db.acquire()`, not a view.
- `TaskScope` must stay `pub` + `#[doc(hidden)]`; it appears in `erased.rs`'s
  `IntoFuture` type (E0446 otherwise).
- Build only through `scripts/orm/cargo.sh` (-j4, conformance -j2). Restart pg before pg
  runs; pg `58P01` is environmental (restart and rerun).
- Known flakes: `w4_runner::postgres_lock_times_out`, suite_i `be_dump_pg_range_uuid`,
  suite_l `p1_direct_reads`.
