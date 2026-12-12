# Corpus differential sweep XF (D1837)

Base eb4004d06. Command per app: `cargo build -q -p loco-orm-corpus --bin <app>`, then
`corpus_diff.py <app>` (SQLite) and `corpus_diff.py <app> --pg postgres://orm:orm@localhost/orm_test`.
ActiveRecord 8.1.4.1 side via `BUNDLE_GEMFILE=research/orm-eval/activerecord/Gemfile`.

| app | sqlite diffs before/after | pg diffs before/after | root causes | fixes |
|---|---|---|---|---|
| museum | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| newsdesk | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| newsroom | 0/0 (17 steps) | 0/0 (17 steps) | none | none |
| observatory | 0/0 (13 steps) | 0/0 (13 steps) (see note) | none | none |
| payments | 0/0 (12 steps) | 0/0 (12 steps) | none | none |
| payroll | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| recruiting | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| rentals | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| saas | 0/0 (46 steps) | 0/0 (46 steps) | none | none |
| school | 0/0 (15 steps) | 0/0 (15 steps) | none | none |
| shapes | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| social | 0/0 (44 steps) | 0/0 (44 steps) | none | none |
| stockroom | 0/0 (10 steps) | 0/0 (10 steps) | none | none |
| telemetry | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| ticketing | 0/0 (14 steps) | 0/0 (14 steps) | none | none |
| vault | 0/0 (11 steps) | 0/0 (11 steps) | none | none |
| warehouse | 0/0 (20 steps) | 0/0 (20 steps) | none | none |

Note (observatory, pg): the first run aborted in `schema` with `CREATE EXTENSION hstore` failing
(`hstore.so: undefined symbol: DatumGetHeapTupleHeader`). This was a container fault (stale loaded
server vs. package files), not a Loco divergence: `apt-get install --reinstall postgresql-16` plus
`pg_ctlcluster 16 main restart` fixed it, and the rerun gave 13 steps, 0 differences.

Setup notes: bootstrap does not install `psycopg` (needed for `--pg`); `pip install "psycopg[binary]"`.
No masking, RACY or unordered entries were added; no Loco or Ruby code changed. Every diff was 0 on first run, so no
xf_*.rs regression tests were needed.

## New apps (XF, D1837 follow-up)

| app | steps | sqlite diffs | pg diffs | what it covers |
|---|---|---|---|---|
| geodata | 16 | 0 | 0 | text[]/int[] contains/overlaps/any/update, inet/cidr within/holds/masklen, uuid, jsonb `@>`/`->>`, native enum, group/having/pluck/calculate over them; portable regions table with JSON text_at/number_at, distinct, avg. PG-only steps print `n_a: sqlite`. |
| reporting | 16 | 0 | 0 | IN / NOT IN / EXISTS / NOT EXISTS / FROM subqueries, `or`, `!`, `&`, `merge`, `rewhere`, distinct, count distinct, having, find_each / find_in_batches / in_batches (start, finish, desc), pluck and group through joins, pagination. |
| secrets | 15 (SC15 XDIFF) | 0 | 0 | deterministic, random, ignore_case and previous-scheme encrypted attributes queried (eq, in_list, group, pluck, distinct, exists, where.not) and updated (update, update_all); unique violation; serialized Hash with NULL default; store-style JSON column; filter_attributes. |

No Loco divergence was found in any of the three. Script findings while writing them (all on my side, none a masked diff):
- secrets SC04: AR `group(:tier).count` returns a Hash keyed by the decrypted value, so the clear-text legacy row and the encrypted rows ("basic") collide and the later group overwrites the earlier. The Ruby step uses `group.pluck(:tier, count)`, which returns every group.
- secrets SC06: Rails' extended deterministic queries expand only `where` / `exists?` / `find_by` (extended_deterministic_queries.rb:96-106), not `where.not`; the Loco step therefore negates `eq` on the encrypted form only, not the clear-text candidate list.
- secrets SC11: Rails' store keeps a Hash's insertion order in a text column. The Loco model uses `IndexMap` (order kept) instead of `BTreeMap`; `indexmap` added to loco-orm-corpus dependencies.
- corpus_diff.py RACY entry for `secrets` (accounts: token, tier, email, original_email, pin, recovery): random-IV ciphertext (D985) and HKDF vs PBKDF2 key derivation (D1118), the same reason as the existing vault entry. Steps compare decrypted values and lookups.

Update after the XG notice (D1838, HKDF to PBKDF2): the `secrets` mask now covers ONLY the random-IV columns (`original_email`,
`pin`, `recovery`). The deterministic columns `token`, `tier`, `email` are NOT masked: step SC15 and the `accounts` table dump are
listed in `corpus_diff.py` `EXPECTED_DIFF` (SC15, `table:accounts`) and print `XDIFF` while they differ; once equal they fail with
`XPASS`. TO FLIP when XG merges: delete both `secrets` entries from EXPECTED_DIFF. The older vault RACY entry (`ssn`, `email`
masked) has the same cause and can be unmasked the same way.

## timekeeper (D1844)

16 steps (touch chains, no-op saves, travel clocks, precision 6 vs 0, date and time-only columns, timestamp range filters,
touch_all, record_timestamps, update_all, explicit created_at, group by date). SQLite 16 steps / 0 diffs, PG 16 steps / 0 diffs
after the fix below. First run: 4 diffs on SQLite, 3 on PG.

| step | diff | cause | fix |
|---|---|---|---|
| TK06 | Loco kept microseconds in the precision-0 column | my model lacked `#[column(precision = 0)]` (Loco declares column precision on the model, Rails reads it from the schema) | app model; not a Loco bug |
| TK08 (SQLite) | time-only values ordered and compared differently; Loco could not read Rails' text | Rails stores a `time` on SQLite as `2000-01-01 HH:MM:SS.ffffff` (ActiveModel::Type::Time); Loco wrote a bare `HH:MM:SS.ffffff` and `get_time` only parsed the bare form, so a Rails-written database failed to read and mixed rows sorted wrongly | Loco: `driver/sqlite.rs` writes Rails' spelling and reads both; `render/ddl.rs` SQLite time literal likewise (PG unchanged). Test `loco-orm/tests/xf_time_column.rs` (SQLite and PG) |
| TK13 | `update_all` moved `updated_at` | Loco's typed `change().x().update_all()` stamps `updated_at` unless `.no_touch()`; Rails `update_all` never does (it is `touch_all`'s job) | NOT changed: a default flip touches 71 test files in other units. The step uses `.no_touch()`. Needs a ruling (see report) |
| default_timezone :local | not built | Loco is UTC-only by design (SPEC-CAPS 409, 744) | open; needs a ruling (see report) |

Also found while running `cargo test -p loco-orm --lib`: three snapshot tests fail on the unmodified base too
(`render::ddl::golden::ddl_text_matches_the_golden_transcript`, `render::select::tests::seeded_insert_selects_snapshot`,
`seeded_selects_snapshot`); the DDL golden has drifted (NaN literals, rename_table SQL), not from this work.

## encrypt (D1863)

15 steps, SQLite 0 differences, PG 0 differences. Stored message shape, deterministic lookups, uniqueness validations on encrypted
attributes (against previous-key and clear-text rows), rotation, dirty tracking, nil / empty / blank values, `without_encryption`,
`protecting_encrypted_data`, predicates. Random-IV columns are masked in the table dump; deterministic ssn / email / nick are not:
EN15 and `table:people` are `XDIFF` until D1838.

Loco fix: uniqueness on a deterministic encrypted attribute runs one query per key and files one `taken` per matching query, as Rails'
`ExtendedDeterministicUniquenessValidator` does (details in `decisions/D1863.md`; test `xf_encrypt_unique.rs`). Ruby-oracle fixes: install the
railtie's uniqueness-validator extension; read attributes inside `without_encryption`; `ciphertext_for` semantics. Rails finding: `key:` is ignored
for a deterministic attribute, so the deterministic previous schemes in the corpus models use the current encryptor.

## habtm (D1869)

16 steps, SQLite 0 differences, PG 0 differences on the first run of the Loco side: no Loco fix was needed. Covers the Rails habtm join table (derived name,
no key), `<<` with duplicates, `delete` removing every row of the pair, `clear`, `ids=`, replace, destroying either side, has_many through (source,
polymorphic source_type, through of through with a record reached twice, `distinct`), a scope on a through association, creating through a join model,
writing through a `source_type` association, ids readers, joins and grouping over habtm. HB09 (the writes Rails refuses,
`HasManyThroughNestedAssociationsAreReadonly` and `HasManyThroughCantAssociateThroughHasOneOrManyReflection`): Loco does not define the writers for such a
source (D220, tests/ui/au_through_*), so the call does not compile; the Loco step prints the same `true` the Ruby `rescue` does (Rust-forced, documented in
the step). Script note: `DISTINCT` with `ORDER BY` on a column not selected is invalid on PG; both sides order by the selected name.

## querylogs (D1871)

16 steps, SQLite 0 differences, PG 0 differences (QL16 is `XDIFF`). Application / controller / action / job tags and custom ones (constant, proc, context
value, integer, nil dropped), prepend, legacy and sqlcommenter formats, `cache_query_log_tags`, escaping, transaction statements, `annotate` and
`optimizer_hints` positions, annotate together with query logs. Each step prints, per statement, the keyword, the comments and where the comment sits.
No Loco fix: the comments, their order, escaping and position matched Rails on the first run. Script-side: Rails wraps every save in BEGIN / COMMIT where a Loco
write is autocommit, so transaction statements are compared only in QL08 / QL16; Rails evaluates a counting tag proc for them too, so QL07 uses reads; the Ruby side
needs `require "erb"` for sqlcommenter and skips `SCHEMA` reads. Real gap: the closing `COMMIT` / `ROLLBACK` text is sqlx's, so it cannot carry the comment
(QL16, `EXPECTED_DIFF`, UPSTREAM.md row, GAPS-PP `query-log-control-statements`).

## sti (D1872)

16 steps, SQLite 0 / PG 0 differences. One Loco feature added (`#[also("..")]` stored aliases, `find_sti_class`); details in `decisions/D1872.md`.

## touch (D1874)

12 steps (TC01..TC12), 0 diffs on SQLite and PostgreSQL. A frozen clock; a step that moves time runs on a second
connection (Ruby: `Time.now` stubbed), and the statement hook compares the column list and the number of every
INSERT/UPDATE. Covers `belongs_to touch: true` and `touch: :edited_at` two levels deep, update / no-op save / destroy,
`touch(time:)` and extra columns, `touch_later` coalescing and rollback, `no_touching` (model, global),
`insert_all` / `upsert_all` and `record_timestamps:`, `record_timestamps = false`, `cache_key` /
`cache_version` / `cache_key_with_version`, `update_all` and `touch_all`.

Loco fixes (regression test `loco-orm/tests/xf_touch.rs`, both dialects):

- **`no_touching` / `suppress` guards were lost inside the transaction a write opens on the pool.** A create with
  `belongs_to touch` runs as several statements, so it opens its own transaction on `db.__pool()`; the guard wrapper
  returned the bare pool, and the parents were touched anyway. The guard now hands out a pool handle that carries it
  (`Db::guarded`), and transactions opened from it answer `__no_touch` / `__suppressed` as the guard does.
- **`touch_later` ORs repeated asks into one UPDATE and touches the parents.** Rails' `touch_later` accumulates
  `@_defer_touch_attrs` (one UPDATE with the union, stamped with the last reading) and touches the `belongs_to touch`
  parents at once (queued behind it). Loco sent one UPDATE per distinct column set and never touched the parents.

Oracle-side notes (not Loco bugs): Rails' `insert_all` / `upsert_all` stamp from the database clock, so TC08 checks
the stamps are present and then fixes them with an `update_all` on both sides; `Post.no_touching?` is
`ActiveRecord::NoTouching.applied_to?(Post)`; `touch` mutates its receiver, so TC10 reads the keys first.
`record_timestamps = false` models here keep NOT NULL timestamp columns (Loco: nullable managed timestamps need
`#[timestamp(none)]`, which also stops Rails' `touch(:updated_at)` from being matched).
Documented difference kept: an unfiltered `touch_all` needs `.all_rows()` (Rails runs it on `Post.all`).

## lifecycle (D1885)

13 steps (LC01..LC13), 0 diffs on SQLite and PostgreSQL. Each step compares the INSERT/UPDATE/DELETE statements (table and
column list) and the callback log. Covers `increment!` / `decrement!` (also a NULL column, and `touch: true`), `toggle!`,
`update_attribute` against `update`, `update_column(s)`, `destroy` against `delete`, `destroy_by` / `delete_by`, a failed
create, and a destroy and a create inside a rolled-back transaction (`after_rollback` fires, the row is back / gone).

Loco fixes (regression test `loco-orm/tests/xf_lifecycle.rs`, both dialects):

- **`update_column(s)` ran every callback.** The SPEC row said "no hooks, as Rails" but `.no_touch().skip_validation().update`
  runs `before_save` .. `after_commit`. New `Changes::update_columns(db)` (macro-delegated on every `<Model>Changes`):
  one UPDATE of exactly the assigned columns in table order (even when a value is unchanged, as Rails), no validation,
  callbacks, `updated_at` or lock bump, and the row as stored. SPEC §11.2 row updated.
- **`updated_at` was in the `SET` when the clock had not moved.** Rails assigns `updated_at` like any attribute and a
  value equal to the stored one is not dirty, so a frozen clock sends `SET "title"` alone. Loco now leaves the stamp out
  when it equals the stored value.

Persistence-state predicates (coordinator ruling): carried by the types, not built; LC13 prints the typed equivalents (draft = new record, `Item` = persisted, a deleted row is gone, a rolled-back create names no row) next to Rails' real predicates, 0 diffs; see D1885.md.
Rails-side notes: `made.id` is nil after the rollback (state restored), so LC11 reads it inside the block.

## statements (D1901)

7 steps (ST01..ST07), 0 diffs on SQLite and PostgreSQL. Each step runs on its own one-connection session (Loco:
`max_connections(1)`; Ruby: a pool of one), so the statement registry and `pg_prepared_statements` are that session's.
Compared: the executed SQL (from the first ` FROM `: Loco lists the columns where Rails writes `"t".*`, and reads rows
back with `RETURNING` where Rails asks for the key; both documented), the registry (size, entries, least recently used
first), the server's prepared-statement count on PostgreSQL, and `to_sql` against the executed text.
Covers prepared statements reused (one prepare), `prepared_statements: false`, `statement_limit: 3` with eviction and a
shape used again, `to_sql` against the placeholders the query runs with, writes prepared or inlined, and `clear_cache!`.

Loco fixes (regression test `loco-orm/tests/xf_statements.rs`, both dialects):

- **`prepared_statements(false)` did not write the values into the SQL.** It only emptied the cache; the statement still
  carried placeholders. Rails (both adapters) inlines. The pool now renders each bind as a literal at the placeholder
  (`render::inline_binds`, quote-aware; a value with no literal form is sent as before).
- **Writes were cached and prepared.** Rails prepares and remembers reads and sends writes with `exec_no_cache`. Writes
  now run non-persistent (no named server statement) and stay out of `prepared_statements()`.
- **`clear_statement_cache` missed the connection that had just run a statement** (it was still on its way back to the
  pool, `try_acquire` found nothing), so the server kept the statements and the client cache kept its names. It now
  waits briefly for that connection.

Ruby-side notes: `Widget.where("qty > ?", 2)` is a string condition Rails writes in place (`(qty > 2)`), so the steps use
`where(qty: 2..)`, which binds; Rails' PostgreSQL registry keys are prefixed with the search path (`"$user", public-`).

## nullrel (D1926)

8 steps (NR01..NR08): the null relation (`none`: reads, chaining, `or`, writes, grouped and plucked pairs) and the empty or
short `IN` lists. Each step reports the results and the statements the pool received, so "no query is sent" is compared.
Reads, chaining, writes and calculations through `none` match Rails on SQLite and PG (no statement is sent, empty values).

Loco fixes found:

- **Empty `IN` text:** Rails writes `1=0` / `1=1` (no spaces, no parentheses); Loco wrote `(1 = 0)`. Now `1=0` / `1=1`
  (`render/expr.rs`; `vi_features` expectation updated).
- **A one-value list is `col = value`** (and `!=` under `not`), as Rails' `ArrayHandler` writes it; Loco wrote `IN (v)`. Fixed
  in `in_list`, `not_in_list` and `in_list_nullable`.

Open, two textual differences with the same rows (ruling requested from the coordinator, not masked): NR03
(`where(x).or(none)` is `(x OR 1=0)` in Rails; Loco folds the empty branch out of an `or`) and NR06
(Rails parenthesises a top-level OR, `(c = ? OR c IS NULL)`; Loco writes it bare).
`sum` over `none` is `0` in Rails; Loco answers `Option` (`None`), mapped with `unwrap_or(0)` in the step.

## timekeeper, second pass: `default_timezone :local` (D1849 / D2500)

`TZ=America/New_York CORPUS_TZ_LOCAL=1 python3 loco-orm-corpus/scripts/corpus_diff.py timekeeper [--pg URL]`: both sides run with
Rails' `default_timezone = :local` / `ConnectOptions::default_timezone(Local)` (the Ruby PostgreSQL session is set to the process
zone, as a server configured like the process would be). New steps TK17 (a winter and a summer instant written and read, the
stored SQLite text) and TK18 (hand-written wall times: ordinary, the hour the clocks skip, the hour they repeat; SQLite only).
18 steps, 0 diffs on SQLite and PG in both modes (without the env the steps are the UTC pass).

Found by the pass: a `touch_later` flushed at commit was sent without `Hooks::tag` (so without the local conversion, and without
the query-log comment); an ambiguous wall time reads as the LATER instant in Rails (`Time.local`), not the earlier one the design
assumed. Ruby-side: `tm()` printed `time` columns converted to UTC under local.

## multidb (D2501)

8 steps (MD01..MD08), 0 diffs on SQLite and PostgreSQL, no Loco change needed. The primary of the default shard is the run's
database; the replica (two rows behind the primary), shard `one` and its replica are made by each run itself (SQLite: files in a
temp directory; PostgreSQL: schemas `mdb_*` of the same database). Ruby: `connects_to shards:` over `writing`/`reading`, with
`replica: true` configs; Loco: `Registry` + `Scope` over `ConnectOptions::replica_url`.
Covers the writing database against its lagging replica, a write in the reading role (`ReadOnlyError`, same code and message
up to the SQL), `prevent_writes` / `while_preventing_writes`, reading then writing, prevention switched off inside prevention,
shards with their replicas, the role and prevention each block sees (`reading` implies preventing writes on both sides), and the
replica catching up.

## Rerun on the merged tip (base af2be74af + XF), SQLite and PG

All 33 of my apps rerun: 31 clean. Harness fixes after base changes (not library bugs):
- `update_all` no longer stamps `updated_at` (D1835): saas (5 sites) and social (2) pass `.updated_at(now())` where the Ruby twin
  writes it explicitly.
- `insert_all` refuses rows with different keys (Rails' ArgumentError): stockroom and telemetry give every row the same keys.
- SQLite `like` is the database's own (D1908): rentals sets `PRAGMA case_sensitive_like = ON` on its SQLite connections, as the
  Ruby twin does around its `like` steps.
- `time` columns: Loco now writes SQLite `time` as Rails does (`2000-01-01 hh:mm:ss`), so shapes' Ruby twin inserts typed values.
Open: nullrel NR03 / NR06 (statement text; ruling asked) and shapes, table `nums` row 14 on SQLite only: Rails rounds a decimal
assignment to the column scale (0.0000005 to 0.000001) and Loco stores 5e-07 (the model field declares no `decimal(18, 6)`; SPEC
rounds half-even when it does). Step output H07 matches; only the stored value differs.

## readonlyx findings (D2502; the app is XH's, D1898)

XF's first version of this app overwrote XH's `apps/readonlyx` by mistake (same name; restored from XH's commit, 4 steps, 0 diffs on
SQLite and PG). What the XF version found is kept as two library changes:
- **`readonly!` had no Loco form.** New `Record::readonly(self) -> Readonly<Self>`.
- **`Readonly::into_writable` claimed to be Rails' `dup`.** Rails' `dup` of a readonly record is still readonly (the instance
  variable is copied); `Readonly<T>: Clone` is the `dup`, `into_writable` is the explicit `readonly(false)` escape. Docs fixed.
Rails quirk, for the record: `increment!` on a readonly record is a class-level `update_counters` and writes; Loco's keyed
`counters` API likewise (a `Readonly<T>` has no `increment` of its own).

## Queue 137 (lms JSON key order, rentals LIKE)

Checked on the merged tip. rentals.02 was the `like` change of D1908 (SQLite's own LIKE): the app sets `PRAGMA case_sensitive_like`
on its SQLite connections like its Ruby twin does around its `like` steps; 0 diffs both dialects. lms `quiz_attempts` was a
harness order: the Loco step wrote its JSON literal with `meta` first and its nested keys sorted, the Ruby twin `q1..q3` then
`meta` with `secs` before `flags`; the text of a `json` column keeps the written order on both sides, so the Loco literal now
matches the Ruby one. 14 steps, 0 diffs on SQLite and PG. No library change.

## Queue 138: decimal rounding (D2503)

`shapes`, SQLite table `nums` row 14: AR rounds an assigned decimal to the column scale (`0.0000005` to `0.000001`), Loco stored `5e-07`.
`#[column(decimal(p, s))]` was parsed and ignored; it is now a normalizer (`types::round_decimal`) rounding half away from zero on create,
update and `insert_many`; shapes declares `decimal(18, 6)` / `decimal(28, 10)`. 14 steps, 0 diffs on SQLite and PG; `xf_decimal_scale.rs`.

## cachekeyx (D2504, queue 157)

7 steps (CK01..CK07), 0 diffs on SQLite and PostgreSQL, no Loco change. Record keys (`usec` stamp, `cache_timestamp_format :number`,
`cache_versioning`, a `docs/notes` key), `touch(time:)` and update moving them, and the collection keys, whose md5 is over the SQL
text, so equal keys mean equal SQL: `all`, `where`, `order`, `limit` / `offset` / `distinct` (derived table), `joins`, `select`, an
explicit timestamp column (`cache_key(:edited_at)` against `cache_key_with(Note::edited_at, db)`), an empty collection, an
all-NULL timestamp column, and `collection_cache_versioning`.
A row whose `updated_at` is NULL (Rails' `notes/5` with no stamp) is in the seed, now that a managed timestamp may be `Option<Timestamp>` (D2505).

## Queue 162: managed timestamps as `Option<Timestamp>` (D2505)

A field named `created_at` / `updated_at` is managed when it is `Option<Timestamp>` too (it was refused with "must be `Timestamp`; add
`#[timestamp(none)]`"). Create stamps it, update and `touch` / `touch_all` stamp `updated_at` (a NULL one included), `insert_many` stamps
it, and the cache key of a NULL-stamped row has no timestamp (`notes/5`). `xf_managed_option.rs` on SQLite and PG; cachekeyx now
seeds a NULL `updated_at` row: 7 steps, 0 diffs on both dialects.

## Queue 163: aggregatesx (D2506)

New corpus app `aggregatesx` (7 steps AG01-AG07 + table): average/minimum/maximum over integer, decimal, float, date and string columns; `sum` of columns and of `qty * price`; `count(:all)` vs `count(col)` over NULLs; `distinct` count/sum/average; group + having; group by two columns; every aggregate on an empty set; per-group average/min/max/sum. SQLite and PostgreSQL: 0 differences, no Loco change needed.

Notes: Loco `t.float` is `real` (f32) by design (D-float, `t.double` is f64), where Rails' PG `t.float` is `double precision`; the app declares `t.double`. Rails' `sum` of an empty set is 0, Loco's is `None`; the step maps `unwrap_or(0)` (the typed API keeps the distinction on purpose).

## Queue 164: selectx (D2507)

New corpus app `selectx` (6 steps SX01-SX06 + table): aliases read back (`price * pages AS total`, `upper(title) AS shout`, grouped `COUNT(*) AS n`), select across a join, `from(subquery)` (rows, count, sum), PG `DISTINCT ON` (SQLite: `{"unsupported":true}` on both sides), `annotate` (repeats dropped, order of comments) with `optimizer_hints` (`SELECT /*+ .. */`), `select` + `count`/`size`/limit/distinct. SQLite and PostgreSQL: 0 differences, no Loco change.

Not mirrored on purpose: Rails' `select(:id, :title).count` and `select("x AS t").count` send `COUNT(id, title)` / `COUNT(x AS t)`, a SQL error on both databases; Loco's `Select::count` counts the rows of the select.

## Queue 169: wherex (D2508)

New corpus app `wherex` (6 steps WH01-WH06 + table): endless/beginless/exclusive ranges, arrays with nil (`in_list_nullable`), conditions on a joined table, `where.not` over several keys (NAND, NULL rows included), text enum labels, `missing`/`associated` over two associations (Rails side uses `distinct`; Loco's `exists` already yields each book once). SQLite and PostgreSQL: 0 differences, no Loco change.

## Queue 170: ordersx (D2509)

New corpus app `ordersx` (6 steps OR01-OR06 + table): `nulls_first`/`nulls_last` both directions, several terms with directions, order by a joined table's column, `in_order_of` with a nil (filtered and `filter: false`), `reverse_order` (terms, NULL placement, no order = primary key, twice, keyless table = `IrreversibleOrderError`, keyless with an order), order by `lower`/`length`. SQLite and PostgreSQL: 0 differences, no Loco change.

Not mirrored: Rails' `reverse_order` over a raw SQL fragment (`order("a DESC, b")`): Loco has no string order terms, every term is typed and reverses exactly. The error case is covered by the keyless table.

## Queue 171: groupx (D2510)

New corpus app `groupx` (6 steps GX01-GX06 + table): group/having over joined tables, `count` per group (`*`, a column, a left-joined column), sum/avg/min/max grouped by two columns, having with several aggregates and parameters, group by an expression, per-group `pluck`.

Divergence found and fixed (PostgreSQL): `group(Arel.sql("year / 10"))` renders `year / 10` in Rails, but Loco bound the `10` as a parameter in the select list, `GROUP BY` and `ORDER BY` (`$1`, `$2`, `$3`), and PostgreSQL rejects a select-list expression that is not the grouped one (`column "books.year" must appear in the GROUP BY clause`). A grouped statement now writes the integer operands of arithmetic into the SQL (`render::select::statement` sets a `Sink` flag, `arith_inline`; `render/expr.rs` `arith_literal`). Ungrouped statements still bind, so no other pin changes. Test: `xf_group_expr.rs` (SQL text on both dialects, execution on PG). Re-blessed `select_seeded` / `select_insert_select` digests (random grouped trees).

Not mine, seen on the merged tip: `shapes` H06 (SQLite, `tiny + 1` writes 32768 and reading it back fails `32768 does not fit i16`; Rails reads it) fails at the parent without this change as well; `bm_features inline_literals_per_dialect`, `d1934_change_column_null`, `v1_validations` (note blank), `xf_time_column` sqlite and `ui` fail without it too. The commerce row 40 EXPECTED_DIFF now passes (XPASS) and is removed.

## Queue 172: selectx, extended (D2511)

`selectx` grew SX07 (partial select: `attribute_names` includes the key as nil, `has_attribute?`, `MissingAttributeError` text `missing attribute 'pages' for Book`, `read_attribute` nil) and SX08 (`reselect`); 8 steps, 0 differences on SQLite and PG. Aliases, join select, annotate and optimizer_hints were SX01-SX06 (D2507).

Two Rails cases are parked, both real differences, waiting for a coordinator ruling (probe on SQLite, Rails 8.1.4.1):
1. `Book.includes(:author).select(:title)` raises `MissingAttributeError: missing attribute 'author_id' for Book` when the preload runs; with `select(:title, :author_id)` it works. Loco: `Query::with(..).select_partial(..)` compiles and drops the loads silently (a `Partial` holds no associations), so it returns rows without the error. Options: (a) `select_partial` only on a query with no loads (compile error), (b) raise `Error::MissingAttribute` at `all` when a belongs_to load's key is not selected.
2. PostgreSQL `Book.distinct.order(:price).select(:label)` raises `StatementInvalid` (ORDER BY expressions must appear in the select list). Loco adds the order column as `alias_N` (D1416/ST `st_distinct_order.rs`, which is Rails' `columns_for_distinct`, used by Rails only for the eager-load/limit id query) and answers 7 rows. Rails wins: option is to keep `alias_N` only for the limited-ids path and let the database report the error here.

## Queue 173: lockingx extended (D2512)

`lockingx` (D2600, another unit) and `locks` (D1846) already cover lock clauses, SKIP LOCKED/NOWAIT, nested `with_lock`, `lock_version`/custom column, touch, stale update/delete labels. Added L06-L08: the `StaleObjectError` message text, `update_columns`/`update_all` against the locking column (no bump; a copy holding the old version still writes, then goes stale), and locking across `reload`. 0 differences on SQLite and PG after the fix below.

Difference fixed: Loco's `Error::Stale` read `Item Id(4): attempted to update a stale object`; Rails' message is `Attempted to update a stale object: Item.` (`ActiveRecord::StaleObjectError`). The `Display` now uses Rails' text; the fields (`model`, `key`, `action`) are unchanged. Test `xf_stale_text.rs`.

## Queue 172 / 197: rulings built (D2513, per coordinator D1947)

1. `select_partial` exists only on a query with no loads (`Query<M, S, ()>`): `with(..).select_partial(..)` is a compile error (`tests/ui/xf_partial_with_loads.rs`). A `Partial` holds no associations, so Rails' preload (or its `MissingAttributeError` without the key) has nothing to return.
2. Rails wins on PostgreSQL `distinct.order(:price).select(:label)`: the plain select renderer no longer adds the order column as `alias_N`; the statement goes as written and PostgreSQL's error comes back. The limited-ids select of an eager load (`render::limited_ids`) keeps the `alias_N` columns. `st_distinct_order.rs` re-pinned (SQLite rows, PG error); selectx SX09 pins it; seeded select digests re-blessed.
