# TRIAGE T1e shard 3 of 8

Authority: SPEC-CAPS.md. Every row was judged from the Rails test body, not its name.

## Scope
24 manifest files, 851 rows reviewed (all triaged). 92 rows changed (each carries a `t1e:was:<old>` tag).

## Changes (old -> new, rows)
- port -> na(R03): 22 (string where/having/joins/exists, bind-variable and `find_by("sql")` tests)
- port -> deferred(named-window) 18, from-subquery 6, eager-load-join 5, set-ops 2, full-join 2, virtual-attributes 2, relation-merge 2, autosave 1, create-with 1, dirty-tracking 1, touch-columns 1
- port -> na(R12): 7 (Update/DeleteManager statement structure)
- port -> compile-fail: 3 (string ids passed to `find`)
- compile-fail -> deferred(relation-merge) 3, secure-token 1, na(R04) 1 (`exists?(false)`), na(R09) 1, port 2 (`exists?` with no args, `where(id: nil)`)
- deferred(schema-dump) -> na(R16): 5
- na(R07) -> deferred(suppress): 5
- na(R04) -> na(R09): 1 (`find` with a block)

## Final counts (shard)
port 282, compile-fail 37, deferred 349, na 183.

## Patterns corrected
Incidental string conditions kept as port, but string conditions that are the subject moved to na(R03); `exists?(false)` is R04 and `find` with a block is R09 per SPEC-CAPS; Arel manager statement structure is R12; named WINDOW, FULL/RIGHT join, Intersect/Except and from-subquery tests moved to their slugs; no-arg `exists?` is not a misuse.

## Unsure rows (tagged `spec-ambiguous`)
- migrator_test #2: unknown migration version (§10.4)
- relation_test #55: empty IN with aggregate pick (§3.2)
- finder_test #13, #39, #79, #80, #82-84: out-of-range integer ids; #85, #271: `find([])` is PART in SPEC; #136: `last(n)` unordered (§1)
- select_manager_test: kept SQL-output tests as port because Limit/Offset/Lock/Union/With/Exists nodes are IN, while manager chaining and introspection stay R12.
