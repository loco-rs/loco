# Handoff: ext-e33 (Postgres isolation verification, core phase 2)

Branch: `claude/orm-unit-ext-e33`, from `claude/orm-unit-core` (`bd092c566`), with integration
merged. `core.md` is the earlier handoff; this note covers what changed after it.

## Done

| SHA | What |
|---|---|
| `bd092c566` | verified: conformance clippy 0; `transactions` binary pg 127/127, sqlite 127/127; `transaction_isolation::` 20x on pg, 20/20 green (L236, L298) |
| `a6018bd8` | `kpi12_elock` `e_lock_timeout` / `e_stmt_timeout`: the contending transaction opened with `pool.transaction` inside the holder block, which now joins (D3822); it runs on a second pool with the same options |
| `f8b68688` | core items 7, 9, 11 and the `marks` dead_code allow (WIP `3808d6a12` brought to green). `Current::transaction_with` takes `AsyncFn` + `AsDbError` like `Db::transaction_with` (its `retry` re-runs the block) |
| `5827263f` | `Db::sync_scope` and `Current::savepoint(name)` (savepoint outside a transaction is `Error::Configuration`) |
| `3f488e96` | nested_through L65/L80 and L317/L332: Rails' `Tagging belongs_to :tag, -> { includes(:tagging) }`, which the test clears between the 5-count and the 4-count. Port: `n1::PostTagging::scoped_tag` (declared scope), `scoped_tags` / `scoped_tagging_tags`; `f1::Tag` gains `has_one :tagging` |

## Open

- `scripts/orm/banned.sh` (protected) still allows only `static SCOPED: Arc<dyn DynExec>`; since
  `4bb92f911` the line is `static SCOPED: TaskScope`. Owner edit needed; banned.sh is red until then.
- Savepoint-only count rows (Rails SAVEPOINT + stmt + RELEASE = 3, ours 1): dirty L373/L392,
  locking L409/L417/L466/L474, hmt delete L420. D170/D184/D200 already rule
  `assert_queries_count` over a savepoint adds `WRAP` (34 uses in ports), so no mappings.toml row is
  needed: the ports (on `ext-e26c` `c42524aff`, `ext-e26a` `9f7ed159a`) can check
  `len() + WRAP`. Not committed here.
- hmt `replace` L674 is a real divergence (not savepoint-only): Rails deletes the leaving join rows
  by key (`DELETE readers WHERE post_id = ? AND person_id = ?`) from the loaded target; ours reads
  the join rows (`SELECT readers WHERE post_id = ?`) and deletes by id. 3 vs Rails' 2 after the
  savepoint pair. Needs a library change in `write/assoc.rs` `replace_in` (delete-by-key) and a
  ruling on the read (Rails reads the target when it is not loaded).
- `clippy -p loco-orm --no-default-features --features postgres --all-targets` does not compile
  (`write.rs` tests use `encryption` without a cfg); with `postgres,yaml,msgpack,encryption,fixtures`
  it is clean. Pre-existing.
