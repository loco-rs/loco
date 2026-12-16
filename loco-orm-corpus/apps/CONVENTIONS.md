# Corpus conventions (shared by all ten apps)

Status: v1, unit M-S1 (2026-12-02). Merges the "Appendix A" block of the M-O1a specs (saas, commerce, cms, social, analytics) and the "section 0" block of the M-O1b specs (jobs, legacy, ledger, booking, messaging) under decisions D25 to D30. Section 12 lists every conflict between the two blocks and the choice made.

These rules exist so that two independent implementations (ActiveRecord in `ruby/`, Loco in `src/`) print byte-comparable output for every step. Where a step says something different, the step wins; report the conflict as a spec ambiguity. Expected values are never written in a spec: they come from the recorded ActiveRecord run (AGENT-RULES rule 5).

Section numbers are stable: the SPECs cite them as "CONVENTIONS section N".

## 1. Run model

- `gen.rs` seeds a database from `(seed, scale, shape-set)`. Scale is 1, 10 or 100. The shape-set is a set of S ids from `maturity/taxonomy.toml` (section 8) and is always extended by the implicit shape `base`. A shape not in the set contributes no rows. A shape never alters the anchor rows of section 5 of the app spec, except where that spec's own `rows.empty` rule names anchors it removes.
- Pseudo-randomness inside `gen.rs` and inside a step derives from `(seed, step id)` only, never from the clock or system entropy (D25, "per-step seed").
- **Workload steps run in order, on one database per side.** The harness (`corpus_diff.py`) runs the steps in id order (B01..Bn, or the app's own id scheme) against ONE database per side, seeded once; it does not clone the snapshot per step. A step sees every earlier step's writes, and where its output depends on them that is the intended behaviour both sides must reproduce. A step that needs a particular starting state sets it up itself, inside the step. A step that says "on its own clone" (for example cms.32) means a clone made inside that step.
- After a writing step, the corpus diff compares the step output and a canonical dump of every table (rows sorted by primary key, values formatted per section 3).
- Anchor rows (section 5 of each spec) exist in every shape-set. A step whose anchor is missing (a `rows.empty` shape that removes it) must still run and print the error its definition gives for "not found".
- SQLite runs with `PRAGMA foreign_keys = ON` and `PRAGMA busy_timeout = 5000` on every connection, on both sides. Without the first, every cascade and every `foreign_key_violation` in these specs is wrong.
- MySQL was dropped as a target (D31). Its settings, type column, collation rules and dialect variants are removed from this file and from the specs; removals are listed in section 12.
- Postgres 16 runs with `TimeZone = 'UTC'`, isolation READ COMMITTED unless a step states otherwise. Steps that depend on isolation state it. SQLite transactions are serialized.
- "In one transaction" uses the dialect's default isolation unless the step names a level. "Savepoint" means a nested transaction that can be rolled back alone.

## 2. Clock

- Each app fixes an instant `NOW` (its section 1 or the line under its title). "Now" in any step means `NOW`. Every timestamp a step writes (including `created_at`, `updated_at`) is exactly `NOW` or `NOW` plus an offset the step names.
- Neither the database clock (`now()`, `CURRENT_TIMESTAMP`) nor the process clock may be used by a step, a default or a trigger. Timestamp columns therefore have no database default; the writer always supplies the value.
- "Today" means the UTC date of `NOW` unless a step names a time zone. tzdata is pinned to 2026e on both sides (D27).

## 3. Output encoding

Each step prints exactly one line: `{"step":"<step id>","value":<value>}`. Object keys appear in the order the step lists them. `corpus_diff.py` re-encodes every line canonically before comparing: whitespace, string escapes and object key order are canonicalised (keys sorted by code point, no insignificant whitespace, non-ASCII emitted raw as UTF-8, only `"`, `\` and U+0000 to U+001F escaped, the latter as lowercase `\u00xx`); values must match exactly (D30). Serializer differences are therefore not differences; value differences are.

| Kind | Printed as |
|---|---|
| integer of any width | JSON number, full signed 64-bit range, never quoted |
| decimal column | JSON string, plain fixed point, exactly the column's scale (`s = 0`: no point); `-` only for a nonzero negative value; no `+`, no exponent; never `-0.00` |
| computed decimal (sum, product, ratio) | as above with the scale the step states; decimals never pass through a binary float |
| ratio | never a float: numerator and denominator, or a decimal string with a stated rounding rule |
| float / double | only where a step says so: JSON number with the shortest round-trip representation; NaN, +inf, -inf, -0.0 as the strings `"NaN"`, `"Infinity"`, `"-Infinity"`, `"-0.0"`; the diff compares floats by value. Otherwise steps print counts or derived integers |
| timestamp | string `YYYY-MM-DDTHH:MM:SS.ffffffZ`, UTC, always 6 fraction digits |
| date | string `YYYY-MM-DD` |
| time | string `HH:MM:SS` |
| boolean | `true` / `false`, whatever the storage (`boolean`, `tinyint(1)`, integer 0/1) |
| enum (any storage style) | its string label |
| `char(n)` | the stored string with trailing U+0020 removed. This is an output rule of the corpus, not ORM behaviour (D28) |
| `string(n)` / `text` | exactly as stored |
| uuid | lowercase `8-4-4-4-12` |
| json column | the JSON value itself, embedded (not a string); the diff canonicalises key order. SQL NULL prints `null`; a JSON `null` also prints `null`; a step that must tell them apart says how |
| blob | lowercase hex string; the empty blob is `""`; SQL NULL is `null` |
| digest | where a step says "digest": `{"chars":N,"sha256":"<hex of the UTF-8 bytes>"}` for text (N in Unicode scalar values) and `{"bytes":N,"sha256":"<hex>"}` for a blob |
| SQL NULL / absent optional relation | `null` |
| error | `{"error":"<label>"}` with a label from section 4, as the value or inside a larger value where the step says |

Rounding rule everywhere: half away from zero (Ruby `BigDecimal#round` default; Rust `RoundingStrategy::MidpointAwayFromZero`).

## 4. Error labels (closed list)

- Database-raised: `not_null_violation`, `unique_violation`, `foreign_key_violation`, `check_violation`, `out_of_range` (integer or numeric overflow, raised by the database or by the client before sending), `deadlock`, `serialization_failure`, `lock_timeout` (includes Postgres `lock_not_available` from `NOWAIT`), `statement_timeout`, `busy` (SQLite `SQLITE_BUSY` after the busy timeout), `read_only`, `connection_lost`.
- ORM-raised: `not_found`, `stale` (optimistic lock lost).
- Application-raised (the step's own logic): `forbidden`, `validation`, `out_of_stock`, `conflict`. A `validation` label may carry a reason suffix `validation:<reason>` (snake_case word) where the step names one; otherwise it is the bare label.

The labels map onto the D14 and D21 error variants and onto the ActiveRecord classes recorded in `oracle/mappings.toml` (D22). A step that returns an error leaves the database unchanged unless it says otherwise. A label outside this list is a spec defect.

## 5. Ordering, NULLs, collations

- Every list says either **Order: total** (compared as a sequence; the order is spelled out and always ends in a key that is unique within the result) or **Order: multiset** (the diff sorts before comparing).
- NULL placement is always stated (`NULLS FIRST` / `NULLS LAST`) and implementations enforce it on every dialect. Defaults differ: Postgres sorts NULLs last ascending, SQLite first. Portable form: `ORDER BY (x IS NULL), x` for NULLS LAST ascending.
- Ordering by text is marked **collation-sensitive** when the result depends on collation. Such steps are compared AR-vs-Loco on the same dialect only, never across dialects. String sort keys named in a total order without that mark hold only values whose order is the same under byte, `C` and case-insensitive collations (the generator guarantees this).
- Removed (D31): the MySQL collation rule (default `utf8mb4_0900_ai_ci`, exact-match columns declared `utf8mb4_0900_bin`). Exact-match columns on SQLite use `BINARY` and on Postgres the database collation; steps that compare strings exactly state it.

## 6. Ids, keys and sequences

- Integer surrogate ids use these ranges unless the app's section 5 states others: anchor rows 1 to 99, shape rows 100 to 999, bulk rows from 1000. Composite-key and natural-key tables have no id ranges. Apps with non-integer keys (jobs names, messaging `A(k)` and `U(k)`) state their own scheme in section 5.
- `gen.rs` inserts explicit keys, then moves each sequence past the maximum: Postgres `setval`, SQLite needs nothing (`INTEGER PRIMARY KEY` without `AUTOINCREMENT`). Counters become `max(key) + 1`.
- Sequences are not transactional. A step may print a key it generated only when that insert is the step's first insert into the table and no insert into that table failed or rolled back before it in the step; otherwise it prints natural keys. Steps that race never print generated ids.
- Table and column names in the schema section are exact, including case. Implementations quote them wherever the dialect would otherwise fold case or reject a reserved word.

## 7. Logical types and dialect mapping

Schemas use these ORM-neutral types. The mapping is the intended physical type. Loco's migrations own the schema, so the mapping is advice to the migration writer, and every deviation must keep the logical behaviour. Aliases in specs: `int` = `integer`, `bool` = `boolean`, `id` = `bigint auto` as primary key, `ref` = a `bigint` column that is a foreign key (the action is stated per column).

| Logical type | Postgres 16 | SQLite | Notes |
|---|---|---|---|
| `bigint auto` (`id`) | `bigint` identity / `bigserial` | `INTEGER PRIMARY KEY` | SQLite reuses the highest freed rowid; PG does not |
| `smallint`, `integer`, `bigint` | same | `INTEGER` | SQLite stores 64 bits for all; the range must be enforced by the client and out-of-range writes are `out_of_range` |
| `string(n)` | `varchar(n)` | `TEXT` | SQLite does not enforce `n`; the client does |
| `char(n)` | `char(n)` | `TEXT` | PG pads on read; SQLite returns what was written. Output trims (section 3) |
| `text` | `text` | `TEXT` | |
| `mediumtext`, `longtext` | `text` | `TEXT` | aliases of `text` (the MySQL size names are gone, D31) |
| `boolean` (`bool`) | `boolean` | `INTEGER` 0/1 | |
| `decimal(p,s)` | `numeric(p,s)` | `NUMERIC` affinity | SQLite stores most decimals as REAL: exactness, scale enforcement and overflow do not exist there. Outputs are still formatted to scale. Flagged per column as **[sqlite-decimal]**. Decimal invariants on SQLite use a stated float tolerance (D26) |
| `double` | `double precision` | `REAL` | SQLite stores NaN as NULL |
| `timestamp` | `timestamp(6)` without time zone, holding UTC | `TEXT` `YYYY-MM-DD HH:MM:SS.ffffff` | The SQLite text format is the one ActiveRecord writes (**unverified** for 6-digit padding; `gen.rs` must write the format the AR adapter reads) |
| `date` | `date` | `TEXT` `YYYY-MM-DD` | |
| `time` | `time(0)` | `TEXT` `HH:MM:SS` | |
| `uuid` | native `uuid` | `TEXT` | binary(16) is not used so both ORMs read it without custom types |
| `uuid_s` | `char(36)` | `TEXT` | lowercase canonical form on every dialect; deliberately not the native type. Used only where a schema says `uuid_s` |
| `json` | `jsonb` | `TEXT` | jsonb normalises key order and drops duplicate keys (last wins); SQLite keeps the text verbatim. Duplicate-key rows are compared within each dialect and logged as divergences (D30). PG `jsonb` keeps big numbers exactly |
| `blob` | `bytea` | `BLOB` | |
| `enum_str(a,b,..)` | `varchar` + `CHECK (col IN (..))` | same | label stored. This is the only string-enum form: native enum types (PG `CREATE TYPE`) are never used (D25) |
| `enum_int{0:a,..}` | `smallint` + `CHECK` | same | integer stored, label printed (the Rails integer-enum style) |

Other dialect facts the specs rely on:
- Partial indexes (`WHERE ..`) exist on Postgres and SQLite.
- Expression indexes such as `lower(email)` exist on both.
- `||` is string concatenation on Postgres and SQLite.
- NULLs are distinct in unique indexes on both dialects (Postgres 15+ `NULLS NOT DISTINCT` is not used).

Dialect notes in a spec are marked **[D]**. They describe what differs and what the step still requires; they never change the expected output unless they say so. `n/a on <dialect>` means the step is skipped on that dialect and recorded as not applicable with the reason given (section 9).

## 8. Coverage ids

The S, C and E ids used in the specs are the ids of `maturity/taxonomy.toml` (full id = axis + `.` + key, for example `S.rows.empty`, `C.conc.8`, `E.race.unique`). The ids the specs used before the taxonomy existed are mapped in `apps/ID-MAP.md`. A step's `Cov:` line lists the values it exercises by itself (deterministic choreography); every step is additionally a target of the fault matrix (`faults.toml`), which injects the network E values. A `Cov:` tag is a declaration; the coverage that counts is the trace recorded during execution (D12).

An S id in a spec's shape table stands for the whole class: the generator must produce every member of that class that the app can carry and the dialect supports (`taxonomy.toml` reading rules). Where an app can carry only part of a class, its section 8 or ID-MAP says so.

## 9. Concurrency steps

- "N tasks" means N concurrent units of work, each on its own connection from a pool of at least N connections (unless the step sets the pool size), released together by a barrier. Where a step names further barriers, every task waits at each of them.
- Outputs of concurrent steps are aggregates that do not depend on scheduling (counts, sorted lists, multisets of outcomes); never ids or orderings that depend on scheduling.
- Retry means: re-run the whole unit of work from the start of its transaction, at most 3 times unless the step states another number, on the retryable labels `deadlock`, `serialization_failure` and `busy`; then report the error. `lock_timeout` is retryable only where the step says.
- Steps whose choreography needs row locks or lock waits (SKIP LOCKED, `FOR UPDATE` waits) cannot be choreographed on SQLite, which has only a database-level write lock. They are `n/a on sqlite` with reason `dialect-lacks-feature` only where no `Unsupported` error is the right outcome; where the ORM is expected to refuse the lock request, D20 applies: the expected outcome on SQLite is `Error::Unsupported` and the cell stays applicable (D29). The step states which case it is.

## 10. `invariants.sql` format

Each invariant is one block per dialect variant:

```
-- @id <app>.inv<NN>[<a-z>]
-- @dialects all | postgres | sqlite | postgres,sqlite
-- @desc <one line>
-- @params :name=<kind>[, :name=<kind>]      (only when the SQL has named bind parameters)
SELECT ... ;
```

- `@id` is `<app>.inv<NN>` with an optional lowercase letter suffix (`legacy.inv04a`); unique within the app. `@dialects` is `all` or a comma-separated subset of `sqlite`, `postgres`. A variant block for a dropped dialect is replaced by one comment line `-- removed (D31, MySQL dropped): <id> mysql variant.` `@desc` is one line. `@params` kinds are `int`, `string`, `uuid`, `date`, `timestamp`; the harness binds each named parameter and documents the value in the SPEC.
- A query returns zero rows when the invariant holds, at any quiescent point.
- An id with dialect variants appears once per variant, in consecutive blocks, with disjoint `@dialects`; together they cover every dialect the invariant applies to. A block's SQL ends at its `;`. Free comment lines (`-- ...`) may follow a block's SQL or precede the next `@id`; they are not part of the SQL.
- Portable SQL means: `WITH RECURSIVE`, `CASE`, `COALESCE`, `EXISTS`, `TRUE`/`FALSE` literals (SQLite 3.23+), no dialect-specific string operators, no `ILIKE`, no casts to dialect types.
- Invariants with no SQL form are checked in harness code and are listed in the SPEC's invariants section; they have no block.
- Dialect-by-design differences (for example SQLite float tolerance on decimals) are expressed as variants and logged as divergences (D26, D30).

`apps/check_format.py` verifies this format.

## 11. App-specific additions

A spec may add to these conventions in its own section 0 under "App-specific additions". It may not contradict them.

## 12. Conflicts between the two source blocks, and the choice made

| # | Topic | Appendix A (saas, commerce, cms, social, analytics) | Section 0 (jobs, legacy, ledger, booking, messaging) | Choice |
|---|---|---|---|---|
| 1 | JSON column output | JSON string holding canonical re-serialisation; JSON null `"null"` | JSON value embedded; SQL NULL and JSON null both `null` | Section 0: embedded value. The diff canonicalises key order (D30), so the string wrapper is not needed. No A step relied on `"null"` |
| 2 | Blob output | `{"bytes","sha256"}` object | lowercase hex string | Hex; the digest object is used where a step says "digest". The A steps that print blobs print small anchors |
| 3 | Float output | printed as shortest round-trip number, specials as strings | never emitted | Only where a step says so, in A's encoding |
| 4 | Error label for FK | `fk_violation` | `foreign_key_violation` | `foreign_key_violation` (matches the other `_violation` labels); A specs renamed |
| 5 | Error `validation` | bare `validation` | `validation:<reason>` | `validation`, with optional `:<reason>` where the step names one |
| 6 | Extra labels | `out_of_range`, `busy`, `read_only`, `forbidden`, `out_of_stock`, `conflict` | `connection_lost` | Union of both lists |
| 7 | Time zone / session settings | stated per dialect (PRAGMAs, sql_mode, TimeZone) | not stated | A's settings adopted for all ten apps |
| 8 | Ordering of text | undeclared text sort columns are binary on MySQL (`utf8mb4_bin`) | sort keys hold values whose order agrees across collations | Moot after D31 (MySQL dropped); the per-column collation declarations were removed from the A specs. B's rule stands |
| 9 | Enum storage | `enum_native` allowed (PG type) | string plus CHECK only | String plus CHECK (D25). `enum_native` removed; cms `page_status` columns become `enum_str(draft, scheduled, published, archived)` |
| 10 | uuid type | `uuid_s` = `char(36)` on all dialects | `uuid` native on PG, `TEXT` on SQLite | Both types kept as distinct logical types; each column keeps the one its schema names |
| 11 | Type names | `bool`, `int`, `id`, `ref`, `double` | `boolean`, `integer`, `bigint auto` | One vocabulary with the aliases listed in section 7; no schema was edited for this |
| 12 | Types only in one block | `mediumtext`, `longtext`, `enum_int`, `date` | `char(n)`, `time` | Union |
| 13 | Id ranges | anchor 1-99, shape 100-999, bulk 1000+ | per-app section 5; key rule 0.7 | A's ranges are the default; section 5 may override; B's 0.7 key-printing rule kept |
| 14 | Anchors under `rows.empty` | the S.empty rule may remove anchors | shapes never alter anchors | Shapes never alter anchors except where the app's own `rows.empty` rule names them |
| 15 | Retries | at most 3, on deadlock, serialization_failure, busy | "the stated number", `lock_timeout` only where the step says | 3 by default, step may state another; `lock_timeout` only where the step says |
| 16 | SQLite and lock-based steps | not applicable on SQLite | n/a where the step says | D29: n/a only where no `Unsupported` is the right outcome, else D20 |
| 17 | Decimal on SQLite | flag `[sqlite-decimal]` | note `[D]` | Both: the flag per column, the tolerance rule in invariants (D26) |
| 18 | Shape/coverage ids | A.8 provisional list | 0.11 provisional list | Replaced by taxonomy ids (section 8, `ID-MAP.md`) |
| 19 | `char(n)` read policy | not covered | trailing spaces trimmed in output | Output rule of the corpus (D28); Loco's read policy is decided elsewhere |
| 20 | invariants.sql | `-- @id` / `-- @dialects` / `-- @desc` | `-- name:` / `-- variant` / `--|` lines | A's markers, extended with `@params` (D30); B ids `INV-J01` become `jobs.inv01` |
| 21 | Output line canonicalisation | proposed decision P-A3 | stated in the block | Stated in section 3 (D30) |
| 22 | MySQL as a target | all ten specs carried MySQL columns, variants and notes | same | D31: MySQL dropped. See the removal list below |

### D31 removals (MySQL dropped)

- CONVENTIONS: MySQL settings bullet (section 3), MySQL error-code mentions (section 4), MySQL collation rule (section 5), `AUTO_INCREMENT` sequence reset (section 6), the MySQL column of the type table and the MySQL-only dialect facts (section 7), the `mysql` dialect and the `ANSI_QUOTES` header rule (section 10). The invariants dialect set is `{sqlite, postgres}`.
- Type names: `mediumtext`/`longtext` kept only as aliases of `text`; cms and saas columns that used them are now `text`.
- invariants.sql: 9 mysql-only variant blocks deleted (analytics.inv01, booking.inv02, inv04, inv05, inv09, cms.inv01, commerce.inv13, legacy.inv04a, messaging.inv12), each replaced by a one-line `removed` comment; `mysql` dropped from 12 multi-dialect `@dialects` lines (one `mysql,sqlite` and eleven `postgres,mysql`). The SQL text of the remaining blocks is unchanged.
- SPECs: MySQL collation notes (`utf8mb4_0900_bin` column notes in saas, cms, analytics, messaging, commerce), saas generated-column variant and `live_flag`, MySQL type notes (`MEDIUMTEXT`, JSON expression default), recursion-limit notes (cms.inv02, analytics.03), `ESCAPE` literal note, `max_allowed_packet`, MySQL-only SQL spellings in dialect lists, and the analytics.35 `E.deadlock` tag (MySQL only). Each removal in a notes list leaves a `Removed (D31)` line.
- Not removed, to review: `E.deadlock` in commerce.31 and social.35 (Postgres can also raise it, so kept); no step existed only for MySQL behaviour apart from the analytics.35 deadlock tag.


## 13. Per-app recipe (pilot: `ledger`, D863)

Copy `apps/ledger` and replace its content. Layout: `apps/<app>/{SPEC.md,invariants.sql,gen.rs,src/{main.rs,schema.rs,steps.rs},ruby/run.rb}`.

1. `Cargo.toml` of `loco-orm-corpus`: add `[[bin]] name = "<app>" path = "apps/<app>/src/main.rs"`.
2. `src/schema.rs`: the SPEC's schema as Loco migrations (`Change` impls, `Migrator::new(db, Migrations::new().add(..)).up()`) plus `#[model]` structs. Loco owns the schema; AR only declares models.
3. `gen.rs` (`#[path = "../gen.rs"] mod r#gen;`, `gen` is a reserved word): raw sqlx only, never the ORM. Seeds anchors (SPEC 5.1), then generated rows from `(seed, scale, shapes)`. Timestamps are written as `YYYY-MM-DD HH:MM:SS.ffffff` (AR's SQLite text form).
4. `src/steps.rs`: `ALL: &[(&str, Step)]`, one fn per SPEC step returning the `value` JSON of CONVENTIONS section 3.
5. `ruby/run.rb`: the same steps with ActiveRecord, `STEPS["Gnn"] = lambda`, one `{step,value}` line each. No AR migrations, no writes under `oracle/`, no recorded traces (D586).
6. Check: `cargo build -p loco-orm-corpus && python3 loco-orm-corpus/scripts/corpus_diff.py <app> [--steps G01,..]`. Exit 0 means step lines and the table dump agree. Any DIFF is classified (Loco defect, Ruby error, spec ambiguity, intentional divergence with a decision id) and recorded in a D-numbered doc.
7. Binary contract: `<app> setup <db>` (migrate and seed), `<app> run <db> [steps]`. PG tier (D647): `<app> schema <pg-url>` runs migrations only, `run` and `ruby/run.rb` accept a `postgres…` URL (Ruby via `scripts/ar_connect.rb`); `corpus_diff <app> --pg ADMIN_URL` drives it.

### 13.1 Fan-out lessons (ledger, 15 of 43 steps agreeing, D864)

- **Order of work:** schema+models → gen.rs → reads → single-connection writes → concurrency/PG. Land each batch of ~15 steps with `corpus_diff` at 0 differences before the next.
- **Aggregates are typed on the Loco side (see 13.2):** the Ruby oracle may sum/group in app code, the Loco side may not. Push filters down and aggregate in the database with `group_by/having/select`, `sum/count_of/count_distinct`, `.filter(cond)` and `Window`. App code only does formatting, zero-filling and top-N where `Select` has no `limit`.
- **Formatting helpers per side** (copy from ledger): `dec(x, scale)` half away from zero, fixed scale, no `-0`; `ts(t)` = `YYYY-MM-DDTHH:MM:SS.ffffffZ`; dates via `to_string`/`to_s`. Do all sorting in app code with a total order stated in the SPEC, never rely on DB collation.
- **gen.rs:** keep money as integers in 1e-4 units, derive balances/counters/snapshots in memory from the generated rows so the SPEC invariants hold at seed; seeded LCG, no `rand`. Give paging/keyset steps enough rows to have a non-empty page 3 (net-zero filler journals work).
- **Composite keys:** `#[model(primary_key = (a, b))]` in Loco, `self.primary_key = %i[a b]` in AR. `Columns` is not implemented for tuples: use `&["a","b"][..]`.
- **SQLite copies:** corpus_diff copies via the backup API; never `cp` a database that may have a `-wal`.
- **Build time:** first build of the crate ~2 min, incremental ~10 s. Run `cargo build -p loco-orm-corpus` once, then iterate on the binary.
- **Reporting:** one D-doc per slice with step counts, ambiguities taken, and any classified DIFF.

### 13.2 Typed-API rule (D587)

The Loco side of every step uses the typed loco-orm API (query builder, associations, aggregates, preload, write API). `raw::query` is allowed only where Loco has no typed form; each use needs a gap line in the app's SPEC or D-doc (step id + missing feature), and that step counts as `deferred(<feature>)`, not agree. `gen.rs` is exempt (raw sqlx by design).

**Aggregate steps (D865).** Where the spec step is an aggregate (group/having/sum/window), loading rows and aggregating in app code on the Loco side bypasses the ORM exactly as raw SQL does, so it does not count as agree. Use `group_by`/`having`/`sum`/`count_*`/`Window`. App-side work is limited to formatting, zero-fill of empty groups, and bucketing the spec marks `[D]`. The Ruby side stays app-side (it is the oracle). A step that agrees only after app-side aggregation is `deferred(typed aggregate)`.
