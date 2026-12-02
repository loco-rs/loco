# Corpus conventions (shared by all ten apps)

Status: v1, unit M-S1 (2026-12-02). Merges the "Appendix A" block of the M-O1a specs (saas, commerce, cms, social, analytics) and the "section 0" block of the M-O1b specs (jobs, legacy, ledger, booking, messaging) under decisions D25 to D30. Section 12 lists every conflict between the two blocks and the choice made.

These rules exist so that two independent implementations (ActiveRecord in `ruby/`, Loco in `src/`) print byte-comparable output for every step. Where a step says something different, the step wins; report the conflict as a spec ambiguity. Expected values are never written in a spec: they come from the recorded ActiveRecord run (AGENT-RULES rule 5).

Section numbers are stable: the SPECs cite them as "CONVENTIONS section N".

## 1. Run model

- `gen.rs` seeds a database from `(seed, scale, shape-set)`. Scale is 1, 10 or 100. The shape-set is a set of S ids from `maturity/taxonomy.toml` (section 8) and is always extended by the implicit shape `base`. A shape not in the set contributes no rows. A shape never alters the anchor rows of section 5 of the app spec, except where that spec's own `rows.empty` rule names anchors it removes.
- Pseudo-randomness inside `gen.rs` and inside a step derives from `(seed, step id)` only, never from the clock or system entropy (D25, "per-step seed").
- **Every workload step starts from the freshly seeded snapshot.** Steps are independent; no step sees another step's writes. Any setup a step needs is part of that step and runs inside it. Read-only steps may share one snapshot; each writing step runs on its own clone per side.
- After a writing step, the corpus diff compares the step output and a canonical dump of every table (rows sorted by primary key, values formatted per section 3).
- Anchor rows (section 5 of each spec) exist in every shape-set. A step whose anchor is missing (a `rows.empty` shape that removes it) must still run and print the error its definition gives for "not found".
- SQLite runs with `PRAGMA foreign_keys = ON` and `PRAGMA busy_timeout = 5000` on every connection, on both sides. Without the first, every cascade and every `foreign_key_violation` in these specs is wrong.
- MySQL 8.4 runs with `sql_mode` including `STRICT_ALL_TABLES` and `NO_ZERO_DATE`, `time_zone = '+00:00'`, InnoDB, character set `utf8mb4`, default collation `utf8mb4_0900_ai_ci` unless a column states otherwise (section 5, collations).
- Postgres 16 runs with `TimeZone = 'UTC'`, isolation READ COMMITTED unless a step states otherwise. MySQL's default isolation is REPEATABLE READ; steps that depend on isolation state it. SQLite transactions are serialized.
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

- Database-raised: `not_null_violation`, `unique_violation`, `foreign_key_violation`, `check_violation`, `out_of_range` (integer or numeric overflow, raised by the database or by the client before sending), `deadlock`, `serialization_failure`, `lock_timeout` (includes Postgres `lock_not_available` from `NOWAIT`, MySQL `ER_LOCK_NOWAIT` and `ER_LOCK_WAIT_TIMEOUT`), `statement_timeout`, `busy` (SQLite `SQLITE_BUSY` after the busy timeout), `read_only`, `connection_lost`.
- ORM-raised: `not_found`, `stale` (optimistic lock lost).
- Application-raised (the step's own logic): `forbidden`, `validation`, `out_of_stock`, `conflict`. A `validation` label may carry a reason suffix `validation:<reason>` (snake_case word) where the step names one; otherwise it is the bare label.

The labels map onto the D14 and D21 error variants and onto the ActiveRecord classes recorded in `oracle/mappings.toml` (D22). A step that returns an error leaves the database unchanged unless it says otherwise. A label outside this list is a spec defect.

## 5. Ordering, NULLs, collations

- Every list says either **Order: total** (compared as a sequence; the order is spelled out and always ends in a key that is unique within the result) or **Order: multiset** (the diff sorts before comparing).
- NULL placement is always stated (`NULLS FIRST` / `NULLS LAST`) and implementations enforce it on every dialect. Defaults differ: Postgres sorts NULLs last ascending, MySQL and SQLite first. Portable form: `ORDER BY (x IS NULL), x` for NULLS LAST ascending.
- Ordering by text is marked **collation-sensitive** when the result depends on collation. Such steps are compared AR-vs-Loco on the same dialect only, never across dialects. String sort keys named in a total order without that mark hold only values whose order is the same under byte, `C` and case-insensitive collations (the generator guarantees this).
- MySQL collations: the default is `utf8mb4_0900_ai_ci` (case- and accent-insensitive for `=`, `LIKE`, `UNIQUE`, `ORDER BY`). Columns that are compared, ordered, grouped or declared unique as exact strings, or that must tell case, accents, emoji or trailing spaces apart, are declared `utf8mb4_0900_bin` (NO PAD) in the schema table (D25, D30). The migration DSL must be able to express a per-column collation. Postgres and SQLite columns have no such declaration (Postgres uses the database collation; SQLite uses `BINARY`).

## 6. Ids, keys and sequences

- Integer surrogate ids use these ranges unless the app's section 5 states others: anchor rows 1 to 99, shape rows 100 to 999, bulk rows from 1000. Composite-key and natural-key tables have no id ranges. Apps with non-integer keys (jobs names, messaging `A(k)` and `U(k)`) state their own scheme in section 5.
- `gen.rs` inserts explicit keys, then moves each sequence past the maximum: Postgres `setval`, MySQL `ALTER TABLE .. AUTO_INCREMENT`, SQLite needs nothing (`INTEGER PRIMARY KEY` without `AUTOINCREMENT`). Counters become `max(key) + 1`.
- Sequences are not transactional. A step may print a key it generated only when that insert is the step's first insert into the table and no insert into that table failed or rolled back before it in the step; otherwise it prints natural keys. Steps that race never print generated ids.
- Table and column names in the schema section are exact, including case. Implementations quote them wherever the dialect would otherwise fold case or reject a reserved word.

## 7. Logical types and dialect mapping

Schemas use these ORM-neutral types. The mapping is the intended physical type. Loco's migrations own the schema, so the mapping is advice to the migration writer, and every deviation must keep the logical behaviour. Aliases in specs: `int` = `integer`, `bool` = `boolean`, `id` = `bigint auto` as primary key, `ref` = a `bigint` column that is a foreign key (the action is stated per column).

| Logical type | Postgres 16 | MySQL 8.4 | SQLite | Notes |
|---|---|---|---|---|
| `bigint auto` (`id`) | `bigint` identity / `bigserial` | `BIGINT AUTO_INCREMENT` | `INTEGER PRIMARY KEY` | SQLite reuses the highest freed rowid; PG and MySQL do not |
| `smallint`, `integer`, `bigint` | same | `SMALLINT`, `INT`, `BIGINT` | `INTEGER` | SQLite stores 64 bits for all; the range must be enforced by the client and out-of-range writes are `out_of_range` |
| `string(n)` | `varchar(n)` | `VARCHAR(n)` | `TEXT` | SQLite does not enforce `n`; the client does |
| `char(n)` | `char(n)` | `CHAR(n)` | `TEXT` | PG pads on read; MySQL strips trailing spaces on read; SQLite returns what was written. Output trims (section 3) |
| `text` | `text` | `TEXT` (64 KiB) | `TEXT` | |
| `mediumtext`, `longtext` | `text` | `MEDIUMTEXT` (16 MiB), `LONGTEXT` | `TEXT` | dialect-specific names |
| `boolean` (`bool`) | `boolean` | `TINYINT(1)` | `INTEGER` 0/1 | |
| `decimal(p,s)` | `numeric(p,s)` | `DECIMAL(p,s)` | `NUMERIC` affinity | SQLite stores most decimals as REAL: exactness, scale enforcement and overflow do not exist there. Outputs are still formatted to scale. Flagged per column as **[sqlite-decimal]**. Decimal invariants on SQLite use a stated float tolerance (D26) |
| `double` | `double precision` | `DOUBLE` | `REAL` | MySQL rejects NaN and inf; SQLite stores NaN as NULL |
| `timestamp` | `timestamp(6)` without time zone, holding UTC | `DATETIME(6)`, holding UTC | `TEXT` `YYYY-MM-DD HH:MM:SS.ffffff` | No MySQL `TIMESTAMP` (2038 limit, implicit conversion). The SQLite text format is the one ActiveRecord writes (**unverified** for 6-digit padding; `gen.rs` must write the format the AR adapter reads) |
| `date` | `date` | `DATE` | `TEXT` `YYYY-MM-DD` | |
| `time` | `time(0)` | `TIME(0)` | `TEXT` `HH:MM:SS` | |
| `uuid` | native `uuid` | `CHAR(36)` lowercase | `TEXT` | D25: char(36) lowercase on MySQL; binary(16) is not used so both ORMs read it without custom types |
| `uuid_s` | `char(36)` | `CHAR(36)` | `TEXT` | lowercase canonical form on every dialect; deliberately not the native type (apps whose key started on MySQL). Used only where a schema says `uuid_s` |
| `json` | `jsonb` | `JSON` | `TEXT` | jsonb and MySQL JSON normalise key order and drop duplicate keys (last wins); SQLite keeps the text verbatim. Duplicate-key rows are compared within each dialect and logged as divergences (D30). PG `jsonb` keeps big numbers exactly; MySQL converts numbers beyond 64-bit integers to double |
| `blob` | `bytea` | `LONGBLOB` | `BLOB` | |
| `enum_str(a,b,..)` | `varchar` + `CHECK (col IN (..))` | same | same | label stored. This is the only string-enum form: native enum types (PG `CREATE TYPE`, MySQL `ENUM`) are never used (D25) |
| `enum_int{0:a,..}` | `smallint` + `CHECK` | same | same | integer stored, label printed (the Rails integer-enum style) |

Other dialect facts the specs rely on:
- Partial indexes (`WHERE ..`) exist on Postgres and SQLite, not MySQL. Each partial unique index has a stated MySQL variant (a stored generated column that is NULL outside the predicate, included in the unique key).
- Expression indexes such as `lower(email)` exist on all three (MySQL 8.0.13+ as a functional key part `((lower(email)))`).
- `||` is string concatenation on Postgres and SQLite and logical OR on MySQL: MySQL variants use `CONCAT`.
- MySQL enforces `CHECK` since 8.0.16. MySQL cannot index more than 3072 bytes per key (768 `utf8mb4` characters), which is why long paths are indexed through a digest column.
- NULLs are distinct in unique indexes on all three dialects (Postgres 15+ `NULLS NOT DISTINCT` is not used).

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
-- @dialects all | postgres,sqlite | mysql | ...
-- @desc <one line>
-- @params :name=<kind>[, :name=<kind>]      (only when the SQL has named bind parameters)
SELECT ... ;
```

- `@id` is `<app>.inv<NN>` with an optional lowercase letter suffix (`legacy.inv04a`); unique within the app. `@dialects` is `all` or a comma-separated subset of `sqlite`, `postgres`, `mysql`. `@desc` is one line. `@params` kinds are `int`, `string`, `uuid`, `date`, `timestamp`; the harness binds each named parameter and documents the value in the SPEC.
- A query returns zero rows when the invariant holds, at any quiescent point.
- An id with dialect variants appears once per variant, in consecutive blocks, with disjoint `@dialects`; together they cover every dialect the invariant applies to. A block's SQL ends at its `;`. Free comment lines (`-- ...`) may follow a block's SQL or precede the next `@id`; they are not part of the SQL.
- Portable SQL means: `WITH RECURSIVE`, `CASE`, `COALESCE`, `EXISTS`, `TRUE`/`FALSE` literals (SQLite 3.23+), no `||` outside non-MySQL variants, no `ILIKE`, no casts to dialect types. Apps that double-quote every identifier run MySQL with `SET SESSION sql_mode = CONCAT(@@sql_mode, ',ANSI_QUOTES')`; their file header says so.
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
| 8 | Ordering of text | undeclared text sort columns are binary on MySQL (`utf8mb4_bin`) | sort keys hold values whose order agrees across collations | Both kept, since they are compatible. The binary collation is `utf8mb4_0900_bin` (D30), so A's `utf8mb4_bin` (PAD SPACE) is renamed in the A specs |
| 9 | Enum storage | `enum_native` allowed (PG type, MySQL ENUM) | string plus CHECK only | String plus CHECK (D25). `enum_native` removed; cms `page_status` columns become `enum_str(draft, scheduled, published, archived)` |
| 10 | uuid type | `uuid_s` = `char(36)` on all dialects | `uuid` native on PG, `char(36)` on MySQL | Both types kept as distinct logical types; each column keeps the one its schema names |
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
