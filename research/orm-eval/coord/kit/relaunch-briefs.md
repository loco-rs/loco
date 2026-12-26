# Relaunch briefs (second coordinator, after D268)

Each unit's brief = COMMON-HEAD (with X/branch/decision filled) + its UNIT block + COMMON-TAIL.
Launch: create_session, model sonnet, source https://github.com/loco-rs/loco, revision = full SHA of
the pushed coordinator branch, outcome_branch `claude/orm-unit-<b>`.

## COMMON-HEAD

Read research/orm-eval/coord/remote-common.md, research/orm-eval/coord/unit-common.md (including the new
section "Conformance crate layout (D268)") and research/orm-eval/coord/UNIT-CHECKS.md, then do this brief.

You are Sonnet unit {X}, relaunched by a new coordinator (the old sessions are gone; your work is on your
branch). Your decision is {D} (guide section {G}). Branch: claude/orm-unit-{b}.

Start: `git fetch origin claude/orm-unit-{b} && git checkout -B claude/orm-unit-{b} FETCH_HEAD`, then
`git fetch origin claude/zen-cerf-rrf4oa && git merge FETCH_HEAD` (never rebase). The base now contains
D268: the conformance library is split into crates `loco-orm-conformance/crates/{core,ar1..ar4}`; source
files stay in `loco-orm-conformance/src/**` but modules are registered in
`crates/arN/src/ar_mods.rs` / `assoc_mods.rs` with `#[path]`, NOT in `src/ar.rs`. If your branch added
`pub mod x;` lines to `src/ar.rs`, the merge conflicts there: keep the base's ar.rs and register your
module in the lowest layer whose modules it references (see unit-common.md). A few conformance ui
`.stderr` files now show span paths like `crates/ar1/src/../../../src/...`; that is expected.
The old OOM is gone: each crate peaks under 4.5 GB. Still build with CARGO_BUILD_JOBS=1 or 2.

## COMMON-TAIL

Excluded by design (never build): implicit lazy loading, dynamic finders / method_missing, ambient
connection, dyn Any, string column names. sqlx only in loco-orm/src/driver/. No sea-query/sea-orm.
Protected files (oracle/TRACES.sha256, oracle/schema, mappings.toml, reasons.toml, scripts/orm/*) are
not yours: ask the coordinator.

Other units' areas (do NOT reimplement; gap with the slug and say so): HY D260 (result objects,
reflection, required belongs_to), MI D262 (STI, touch, write SQL), SC D246 (scopes), MS D247
(merge/select), EP D248 (eager/preload), VI D249/D266 (validations, attributes API, precision), KQ D251
(composite keys), AW D252 (association writes, counters, callbacks), AT D254 (attributes area incl.
filter_attributes, aggregations), BM D255 (misc, serialization), NQ D264 (in-memory association reads).

Test strength (reviews reject otherwise): every value Rails asserts checked through the oracle as the
value itself with its type, each on its own key; never fold two values into a sentinel; SQL rows compare
the relation's own statement with only honest equivalence reasons; no self-comparison; reload before
asserting writes; no constant-true checks; no `.is_ok()`/`is_err()` standing in for a value; no `let _`
discarding an asserted value; no `matches!(.. | ..)`; one distinct body per Rails test; explicit order on
implicit-order reads; never hard-code the value you then check. oracle_lint rejects assert!/assert_eq! in
conformance tests.

Workflow: iterate with `scripts/orm/verify.sh unit --through V4 --only <bins>`; right before the full
verify run `ORM_PG_URL=... scripts/orm/precheck.sh` and get PRECHECK PASS, then recreate orm_test
(`su postgres -c "dropdb --if-exists orm_test && createdb -O orm orm_test"`; stale orm_test state gave false
failures); run ONE full unit verify
(no --only) per round; push BEFORE that verify and send the coordinator the SHA so review runs in
parallel; then send the summary line + KPI 4. Do NOT run crate-wide `cargo fmt`. Never commit conflict
markers. Coordinator base moves: merge it again right before your final verify. Report with
send_message @parent (one short message per event: plan, SHA pushed, verify result).

Shared files: new SQL equivalences go in `loco-orm-conformance/manifest/sql-equivalences.d/<unit>.toml`
(never in `sql-equivalences.toml`). UI probes need no list edit (`loco-orm/tests/ui.rs` discovers them).
GAPS-PP, DECISIONS, SPEC and COORD-LOG merge by union: append rows, never reorder or rewrite another
unit's rows, and after a merge check for stale duplicate rows.

## UNIT blocks

### AW (D252, guide §140, branch au)
Tip 5d9578ca (all merged in v72). (1) habtm_destroy_order L13/L56 in associations_aw.rs -> `check_err`
(D259 mapping). (2) MUST-FIX has_one_g2 test_has_one_transaction gap reason (Account before_delete_in
reads firm; port or correct the reason in has_one_g2.rs, D252.md, GAPS-PP). (3) trybuild probe: a write
inside before_delete_in must not compile; aw_features asserts the hook sees uncommitted rows. (4)
callback-writes 3, has-many-counter-live 4, counter-cache-size 3, association-callbacks 5 (habtm
L124-L186), after-commit-dedupe 4.

### MI (D262, D263, guide §144, branch mi)
Tip 714d5471 (940057d2 is being merged by the coordinator in verify 74; your 2 later commits add
uniqueness STI ports, SQLite pass, PG not run). Run a full verify on your tip after merging base. Then:
sti-unscoped-block (Query::join_unscoped), touch-relation / touch-later-has-one / -belongs-to /
touch-statement-count, prepared-statement-registry, in-list-bind-limit, timestamp-second-pair,
before-committed-all-records, counter-touch-merge (one UPDATE for counter+stamp+lock),
recorder-placeholder-options. sti-blank-discriminator stays a gap.

### NQ (D264, guide §145, branch nq)
Tip 93ebdef (be85e5c is being merged in verify 74). (1) transactions retry row au_gaps.rs L396:
`Graph::of(&book)` onto the new author's graph, `tx.transaction(|sp| { graph.save_ref(sp)?;
sp.set_rollback_only() })`, then `graph.save_ref(&tx)`, check `book.reload().related(author).first()`;
(2) 5 validation rows (association presence/absence, never-saved draft); (3) inverse_of on as= /
morph_to, 5 rows (Relation::Inv); (4) relation-unloaded-sql 5, association-scope 4,
association-scope-link 3, collection-proxy 3; (5) trybuild probes; tests for `__targets` on
Through/SetIds/BelongsBoth. All listed in D264.md.

### MS (D247, branch ms)
Tip 41ff05f6 (r2 9501789b merged in verify 73). r3 a0cdb3f1 was red only on 3 stale conformance ui
.stderr (tuples 9-12). (1) from repo root `python3 research/orm-eval/state/decisions/D247-r3fix.py`
(recursive tuple macros to 16/8, SPEC 4.6, GAPS-PP, ms_features); (2) `cargo test -p loco-orm --test
ms_features` sqlite+pg; (3) `TRYBUILD=overwrite` conformance and loco-orm `--test ui`, confirm only
.stderr changed; (4) check other "up to N" SPEC lines; confirm `check_sql` fails on an empty capture;
(5) full verify. Still gapped: arel join-subquery-alias.

### AT (D254, D256, guide §141, branch at)
Tip 44a072b (= verified batch-1 0bf46a3 + 1 doc para); the previous review FIX list is NOT applied.
Re-apply only the test-side fixes from ce59607 (tests/at_*, manifest, src/oracle.rs, ui probes) onto your
tip (`git checkout ce59607 -- <path>`), verify; then re-add features one at a time (present.rs, composed
assign, write/dirty.rs store per-key, filter.rs, serialized.rs NULL-as-default; notes D254-F1..F3,
guide §141/142); macro additions opt-in. FIX list to satisfy: store helper rows -> na(R09); serialized
default-null: build it or gap it (no NULL folding); trivial types row deferred; enum fixture-date mask in
oracle.rs; no `.is_ok()`; legacy null; mislabels; probe diagnostics. You own filter_attributes +
aggregations; VI owns precision and attributes-API rows; multiparameter -> na(R03) ruled. Your earlier
macro growth was what OOMed the old single crate: measure the peak of the crate you add models to
(`/usr/bin/time -v`) and keep it under ~5 GB; ask the coordinator for a new layer if needed.

### BM (D255, D265, D267, guide §142, branch bm)
Tip cbb70c1: misc 236 + serialization 41 green sqlite+pg, no full verify. (1) merge base, full verify,
push, report for review. (2) Rows from the last FIX list still open: 24 quoting rows wrongly na(R15) ->
port via `render::ddl::literal` / `to_sql_inline` (6 that need a SPEC §12 row: booleans 1/0, backslash
doubling, quote_string_no_column — write the row or reclassify with a D note); register all known_gap
slugs in GAPS-PP; has_secure_password -> bcrypt cost 12, 72-byte max, verify cost ceiling, no
short-circuit in authenticate_by, D row. (3) Oracle fixes: oracle-volatile-rows
(base__test_no_limit_offset), oracle-sequence-state (PG bulb id), quoted_date / type_cast_date volatile.
(4) Then base_test (69) + serialization json_shared (17). The `misc`/`serialization` IN_SCOPE change in
scripts/orm/ormlib is the coordinator's (protected).

### EP (D248, guide §136, branch ep)
Tip d2120faf (stale ui stderr re-recorded; the coordinator verifies it for verify 74). Then (all gapped
in GAPS-PP): eager-load-nested-alias (alias_tracker-style alias in Include::eager_joins /
push_forward_joins), morph-nested-preload 3, owner-scoped loader batching, preload-grouped-levels /
ping-pong, preload-loaded-rows, through-table-condition, self-join rows, limiting_and_is_distinct.

### KQ (D251, guide §139, branch kq)
Tip eb69295b (r2 8ad22bd9 merged in verify 73). Review of r3 = FIX: (1) remove the
`r.primary_key.is_none()` guard in query_constraints FK derivation (loco-orm-macros/src/lib.rs ~2307):
Rails derives and raises whatever `primary_key` says (reflection.rb:565-572); restore
`primary_key = (blog_id, id)` in the 3 conformance ui probes so they mirror associations_test.rb
L268/L385/L400. (2) The derived FK name must be `<owner>_id` (Rails derive_foreign_key uses
model_name.foreign_key), not `<owner>_<key>`; add a feature test with a non-`id` key. Nits: kq_set_has_one
probe builds a real `Book` (drop the extra E0308); rewrite the garbled `set` doc in write/assoc.rs; add a
gap row for belongs_to-side derivation on a query_constraints model; mark the stale r2 GAPS-PP
derivation row superseded. Then: composite-key-polymorphic x3 (start at load.rs morph_hop; needs
`#[morph_to(.., id = (a, b))]`), unsaved-owner-relation x4, has-one-through-many,
composite-key-key-change-cascade, relation-primary-key-through.

### SC (D246, guide §134, branch sc2)
Tip f32da115 (needs full verify, then review). Next: (a) reflection-scope-proc 3 -> na(R09) D246 in
manifest/ar/associations/inverse_associations_test.toml (L118/L132/L146), delete the 3 stubs in
associations__inverse_associations.rs, close the GAPS-PP row; (b) none-to-sql: Query::none keeps a
renderable false term (ast.rs:228 fold, is_empty_set ast.rs:710), merge renders `WHERE (1=0) AND ..`; (c)
blank-args `()` for order/group/reorder/reselect/unscope/references/includes/preload/eager_load/joins/
left_joins/optimizer_hints; (d) default-scope-closure-state stays gapped; (e)
create-with-nested-attributes 2, extension-override 2, relation-extending 1,
association-extension-methods 1, where-clause-opaque 2.

### HY (D242, D260, guide §143, branch hy)
Tip 7cac02e6 (review FIX applied, `required` belongs_to built, never verified after merging base because
of the old OOM). Run `ORM_DIALECT=sqlite|postgres scripts/orm/cargo.sh test -p loco-orm-conformance
--test associations -- associations__belongs_to_required reflection__`, `cargo test -p loco-orm --test
hy_required`, then one full verify; check the GAPS-PP merge (result-object rows dropped: MI ported
them). Not built yet: polymorphic `required` re-check (build it next).

### VI (D249, D266, guide §146, branch vi)
Tip d7cba4b7 (review fixes from 5dfe3959 applied; no full verify ever passed). Run
`ORM_DIALECT=sqlite|postgres scripts/orm/cargo.sh test -p loco-orm-conformance --test vi_attributes
--test vi_precision` (watch L183 attribute_names order), one full verify, report for review. Then the
rest of D266: date_time_precision + time_precision (`#[column(precision=n)]`), attributes API / virtual
attributes in attributes_test (25). Not filter_attributes / aggregations (AT owns).
