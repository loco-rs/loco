# Wave 2 briefs (KPI 2 gap closure, after verify 83)

Source: gap analysis of verify 82 (`state/verify/82/oracle-conformance-{sqlite,postgres}.jsonl`, rows with a
`gap` slug; GAPS-PP.md is a stale pilot log, not the live list). SQLite 386 gap rows / 196 slugs; KPI 2 needs
+261 SQLite passes for 98%, so implementation (~305 implementable rows) and honest triage (~81 rows) both count.

Each brief = HEAD (filled) + the unit block + `relaunch-briefs.md` COMMON-TAIL, with its "Other units' areas"
paragraph replaced by WAVE-AREAS below. Launch: create_session, model sonnet, source
https://github.com/loco-rs/loco, revision = full SHA of the pushed coordinator branch, outcome_branch
`claude/orm-unit-<b>`.

## HEAD

Read research/orm-eval/coord/remote-common.md, research/orm-eval/coord/unit-common.md (incl. "Conformance
crate layout (D268)"), research/orm-eval/state/UNIT-CHECKS.md and research/orm-eval/coord/kit/presubmit.md,
then do this brief.

You are Sonnet unit {X} of wave 2. Your decision is {D} (write research/orm-eval/state/decisions/{D}.md and one
`## {D}` block in DECISIONS.md); guide section §{G} if you add user-facing API. Branch: claude/orm-unit-{b}, cut
from the coordinator branch claude/zen-cerf-rrf4oa at the revision you were started on. Integrate later base
moves with `git merge` (never rebase, never force-push). Commit with the repo's default git identity.

Your work list = the live gap rows whose `gap` slug is in your block. List them first:
`python3 - <<'E'` over `research/orm-eval/state/verify/<latest>/oracle-conformance-sqlite.jsonl` (and
-postgres) selecting rows with that slug; send the coordinator a one-line plan with the row count. Port rows
(replace the gap with a real oracle check), or, where a row is genuinely not portable, keep it gapped with a
precise reason. Never mark a row n/a yourself: list n/a candidates in your report for unit TG.
Goal per round: as many rows as possible, smallest-risk first; stop after a complete batch of ~30-60 rows,
push, report, and continue with the next batch after ACCEPT.

## WAVE-AREAS

Wave-1 units (HY, MI, SC, MS, EP, VI, KQ, AW, AT, BM, NQ) are finished; their code is now shared. Read the
D row of the code you change and keep its tested behaviour. Wave-2 ownership (do NOT take another unit's slugs;
if your row needs another unit's slug, gap it with that slug and say so):
AG association writes and memory, AH association reads/scopes/preload/polymorphic, QR relation and
query, BE base/STI/enum/callbacks/transactions, SR serialization and migrations, TG triage (no code).
AG and AH share association runtime: AG owns write paths (save/autosave/destroy/ids writers/counters), AH owns
read paths (scope, preload, eager, inverse, polymorphic lookup). Merge the base often.

## UNIT blocks

### AG (D392, guide §147, branch ag)
association-target-memory, one-statement-write-count, ids-writer-string-keys, callback-chain,
destroyed-by-association, habtm-* (write side), autosave and nested_attributes slugs, through-unsaved-owner,
association-callbacks*, restrict-with-error, replace-failure, before-hook-write in association files.
Expected ~55 rows.

### AH (D393, guide §148, branch ah)
morph-*, association-scope*, composite-key-polymorphic, table-name-prefix, preload-*, eager-load-*,
inverse-of-*, unloaded-relation-value, relation-unloaded-sql, collection-proxy, has-one-through-many.
Expected ~45 rows.

### QR (D394, guide §149, branch qr)
persistence-composite-key, partial-select, scope-select, select-with-loads, merge-*, calc-*,
relation-update-callbacks, create-with, in-list-bind-limit, finder and scoping slugs not listed under AH.
Expected ~40 rows.

### BE (D395, guide §150, branch be)
draft-from-record, table-name-config, enum-*, sti-*, commit-callback-writes, hook-writes, before-hook-write
(non-association files), unsaved-record-equality, readonly, touch-later*, transaction slugs; Postgres-only
serialized-where-text and reflect-schema-qualified. Expected ~45 rows.

### SR (D396, guide §151, branch sr)
serializable-hash, serialized-attribute, custom-coder, serialized-default-null, custom-attribute-type,
change-table-exists-queries, sqlite-rebuild-statement-count, recorder-placeholder-options, other migration
slugs, created-record-sequence-id / oracle-sequence-id (PG). Expected ~25 rows.

### TG (D397, no guide, branch tg)
No ORM code. Per-row triage of: oracle-opaque-value (sqlite and pg), log-subscriber, statement-name, i18n,
instrumentation, cached-statement-event, deprecation, async, query-cache, migration-files-runtime and the
singleton slugs second-database, harness-schema, timing-oracle, schema-dump. For each row decide: n/a (with the
reason category from reasons.toml and a one-line justification tied to the Rails test body) or implementable
(name the owning wave-2 unit). KPI 3 (n/a honesty, ceiling 5%) is at 4.2%: a row is n/a only if it tests
something Loco excludes by design or that has no Rust meaning; when unsure, keep the gap. reasons.toml and
mappings.toml are protected: write your proposed changes as a patch file under
research/orm-eval/state/decisions/D397/ and the coordinator applies it in its own commit. Report counts per
category and the expected KPI 2 / KPI 3 effect.
