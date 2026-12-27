# Ruby oracle (unit O1)

Expected values for the conformance suite, recorded by running Rails' own
ActiveRecord, Arel and ActiveModel tests against the pinned Rails release (PLAN §5.1–5.4,
D3–D6). Nothing in `traces/`, `schema/` or `fixtures/` is written by hand: every
value comes from a Rails process.

## Pin

`RAILS_PIN`: rails tag v8.1.4.1, SHA 3f290b759c8e2ffe7c257951b1255740751355e4.
The Rails tree is not vendored. Clone it at that SHA and pass it as `RAILS_DIR`.
Ruby 3.3.6. Gems are pinned in `Gemfile` / `Gemfile.lock` and installed with
`bundle config set --local path vendor/bundle && bundle install`.

Also needed: PostgreSQL 16 with its server binaries, the `sqlite3` command line program, a C
compiler (for `lib/plain_epoll.c`) and libfaketime (`apt-get install faketime sqlite3 gcc`). Four tests exist only on PostgreSQL 18, one
of them with the `pg_hint_plan` extension; see `modes.tsv` below.

## Regenerating

```sh
export RAILS_DIR=/path/to/rails-8.1.4.1
export ORM_PG_URL=postgres://orm:orm@localhost/orm_test        # role must be able to CREATE/DROP DATABASE
export ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test # optional, for the `pg18` rows of modes.tsv
export ORACLE_PG_PREFIX=/usr/lib/postgresql                    # <prefix>/<major>/bin holds the server binaries
export ORM_MYSQL_URL=mysql://root:orm@127.0.0.1:3306/orm_test
./record_arel.sh                 # traces/arel/
./record_am.sh                   # traces/am/      (ActiveModel; no database)
./record_all.sh sqlite3 4        # traces/sqlite/ and traces/sqlite-rev/   (4 parallel workers)
./record_all.sh postgresql 4     # traces/postgres/
./record_all.sh trilogy 4        # traces/mysql/   (UNUSED, see below)
./dump.sh                        # schema/*.sql (all three) + fixtures/ (from SQLite)
ruby bin/stats.rb                # the counts table below
bin/checksum.sh                  # TRACES.sha256
```

`inscope.tsv` holds every test file of ActiveRecord except Arel's (recorded by `record_arel.sh`) and
MySQL's. `ruby bin/inscope.rb $RAILS_DIR/activerecord` prints only its first seven areas (associations,
callbacks, transactions, migrations, validations, querying, persistence); the files of the other six
(adapters, attributes, encryption, fixtures, misc, serialization) were added later, so do not
overwrite `inscope.tsv` with that output.

One file: `bin/record_file.sh <adapter> test/cases/finder_test.rb`, which reads `modes.tsv` for
the way that file has to be recorded, so nothing is patched in afterwards. `ORACLE_TRACES=<dir>`
writes under another directory; `ruby bin/diff_traces.rb --list traces <dir>` then sorts every
difference from the committed traces into `volatile`, `marks` (only the marks differ), `detail`
(the same object, described further), `order` (the same members in another order, only in the tests
that `unordered.tsv` names) and `answer` (anything else). Floats less than 1e-9 apart are equal: they
are differences of the monotonic clock. A few fields that differ for a reason outside the test (statements of several
threads, a measured time) are listed in `varies.tsv` and count as `volatile`. `--list` prints all but the `volatile` and `order` ones.
`ruby bin/copy_marks.rb traces <dir>` takes over the `schema_queries_volatile` marks that a fresh
recording adds, and nothing else. Only
`ruby -Itest` on Rails' test files is executed (D5); no Rails `bin/` or rake
task is run. Scratch output (logs, per-run traces, SQLite files) goes to
`scratch/` (git-ignored). Locale must be UTF-8; the scripts set `LANG=C.UTF-8`.

## Checking that the traces are current

```sh
RAILS_DIR=/path/to/rails-8.1.4.1 ./check_sample.sh      # 4 files per adapter; the next ones each day
```

It records a sample again and fails on every difference that the committed trace does not mark
volatile. Such a difference means that the recorder, Rails or the environment changed: record
the affected files again, find the cause of each `answer`, and write it down in
`research/orm-eval/state/DECISIONS.md`. The script's header describes the sample and its options.

## Files

| Path | What |
|---|---|
| `Gemfile`, `Gemfile.lock`, `RAILS_PIN` | the pin |
| `inscope.tsv` | `area<TAB>test file`: the 340 in-scope AR test files (13 areas), with the 4 of `test/activejob/`. The 71 files under `adapters/postgresql` and `adapters/sqlite3` have a trace for their own adapter only |
| `lib/oracle_common.rb` | test tracking, the fixed serializer, trace writing |
| `lib/arel_recorder.rb` | Arel hook: SQL from the test's own visitor and from the PostgreSQL, MySQL and SQLite visitors |
| `lib/assertion_recorder.rb` | Minitest assertion hook shared by the ActiveRecord and ActiveModel recorders |
| `lib/am_recorder.rb`, `bin/run_am.rb`, `record_am.sh` | ActiveModel: the shared hook plus validation runs and error lists; one process per file, two runs, merge |
| `lib/isolation_carry.rb` | carries the records of tests that Rails runs in a forked process back to the recorder |
| `lib/ar_recorder.rb` | Minitest assertion hook plus the `sql.active_record` statement log |
| `bin/run_arel.rb`, `bin/run_ar.rb` | process entry points (load Rails' test helper, the recorder, the test file) |
| `lib/typed_values.rb` | assertions whose compared value Rails throws away (a regexp match, a block): what is recorded for each |
| `modes.tsv` | the files that a plain recording gets wrong or cannot see: tests run in a fork, tests recorded alone on a fresh database, tests recorded under `PRAGMA reverse_unordered_selects`, tests of PostgreSQL 18 |
| `unordered.tsv` | tests that record lists of Ruby methods or constants, which have no defined order |
| `varies.tsv` | tests in which some fields differ between two recordings for a reason outside the test, and why |
| `bin/record_file.sh`, `bin/record_all.rb`, `record_all.sh`, `record_arel.sh` | drivers: fresh DB per run, two runs, merge |
| `bin/passes.sh`, `bin/clock.sh` | the two passes, and the shifted clock of the second (sourced by the drivers) |
| `lib/plain_epoll.c` | preloaded in the shifted PostgreSQL server: without it libfaketime stops the server's timeouts from firing |
| `bin/record_isolated.sh`, `bin/replace_tests.rb` | record some tests of a file alone and swap them into its trace |
| `bin/splice_traces.rb` | copies only the `typed` entries of a new recording into a trace |
| `bin/copy_marks.rb` | copies only the `schema_queries_volatile` marks of a new recording into the traces |
| `bin/diff_traces.rb`, `check_sample.sh` | compare a new recording with the committed traces |
| `bin/fresh_db.rb` | drops/creates the per-worker databases |
| `bin/merge_runs.rb`, `bin/merge_fixtures.rb` | stability pass (volatile marking) |
| `bin/dump.rb`, `dump.sh` | schema DDL and fixture rows |
| `bin/stats.rb`, `bin/checksum.sh` | counts, `TRACES.sha256` |
| `config/arconfig.yml.erb` | Rails test `config.yml` for the three adapters (rendered per worker) |
| `traces/arel/**.json` | one per Arel test file |
| `traces/am/**.json` | one per ActiveModel test file, path mirrors `activemodel/test/cases/` |
| `traces/{sqlite,postgres,mysql}/**.json` | one per AR test file, path mirrors `test/cases/`; `activejob/` holds those of `test/activejob/` |
| `traces/sqlite-rev/**.json` | the traces the suite uses for these files when it runs with `ORM_REVERSE_UNORDERED_SELECTS=1`: the `reversed` tests of `modes.tsv` under that pragma, the rest as in `traces/sqlite` |
| `schema/{sqlite,postgres,mysql}.sql` | DDL of the Rails test schema (`schema.rb` + the adapter's specific schema), read back from the DB |
| `fixtures/<set>.json`, `fixtures/_index.json` | every fixture set loaded alone on SQLite; `/` in set names becomes `__` |
| `TRACES.sha256` | sha256 of every file under traces/, schema/, fixtures/ |

## Trace format

Top level: `file`, `ruby`, `activerecord`, `kind` (`arel`/`activerecord`/`activemodel`),
`adapter`, `runs: 2`, `tests[]`. Each test: `id`
(`<file>::<Class>#<name>`; `@<line>` appended when Rails defines two tests with the same
class and name), `class`, `name`, `line`, `outcome` (pass/fail/error/skip in
Rails), `message` if not passed, plus:

- **Arel** `compiles[]`: `line`, `occurrence`, `at`, `node` (Arel node class),
  `own` (`visitor`, `collector`, `value` or `error`), `dialects` (postgresql /
  mysql / sqlite: `{sql}` or `{error, message}`). Dialect SQL is rendered on a
  deep copy of the node with Arel's test `FakeRecord::Connection`, so the quoting is
  FakeRecord's, not a live adapter's.
- **AR** `assertions[]`: `line` (the assert statement), `at` (the line in the test
  body, when different), `occurrence`, `kind` (normalized: `assert_not_x` → `refute_x`),
  `expected`, `value`, `inner` (values of nested assertions, e.g. inside
  `assert_difference`), `passed`, `typed` (the value comes from `lib/typed_values.rb`),
  `equal` (for two objects without a comparable value: what `==` said), `opaque`, `failure`/`error`, `statements[]`
  (`{sql, name, binds?, cached?}` since the previous assertion; SCHEMA queries are only
  counted in `schema_queries`). Tests also carry `trailing_statements`.
  `nested[]`: tests that this test defines and runs itself (`name`, `line`): their assertions are
  the `count` ones from position `first` of `assertions`.
- **ActiveModel** `assertions[]`: as for AR, without statements, and two more fields. `errors` is there
  when the asserted value is an `ActiveModel::Errors`: its errors in order, each with `attribute`,
  `type`, `message` and `full_message`. `validations` lists every `valid?` / `validate` call since the
  previous assertion: `model`, `valid` and the `errors` it left. A `type` that is a symbol is
  `{"__sym": "too_short"}`; a plain string is a message the caller gave.

Serializer (`Oracle.ser`): scalars pass through. Times become UTC ISO-8601 (µs).
Tagged objects: `__sym`, `__decimal`, `__rational`, `__float` (non-finite),
`__set`, `__range`, `__class`, `__regexp`, `__proc` (line), `__exception`,
`__duration`, `__record` (+attributes), `__relation` (records if loaded, else
`unloaded_sql`; the recorder never loads a relation), `__result`, `__errors`,
`__reflection`, `__ipaddr`, `__binary` (base64), `__type` (a type object, by class),
`__column` (+the parts `==` compares), `__node` (an Arel node: its SQL and children),
`__where_clause` (its SQL), `__pairs` (a hash as `[key, value]` pairs, when a key's `inspect`
holds an address), `__struct` (a `Struct`: class and `members`), `__object` (an object with its
own `==`: class and `ivars`). A class without a name is `anonymous#N`, counted per test. Anything
else is `{"__opaque": Class}` and the assertion gets `opaque: true`. Directories of the recording
machine are written as `/rails`, `/oracle` and `/work`, and the databases of every worker (with the
migrator's advisory lock, which Rails derives from the database name) as those of worker 0.

Stability: every file is recorded twice, with a fresh database each time. The second pass has
another seed and another clock: Ruby, SQLite and a second PostgreSQL server run 565 days, 7 hours,
13 minutes and 17 seconds ahead (libfaketime, `bin/clock.sh`), so a value read from the clock
differs even when it is only a date, a year or a weekday. A date that a test itself names is the
same in both passes and stays compared. No column is listed by name. An item whose value differs between the runs gets `volatile: true` and
`volatile_paths` (every path that differs, e.g. `value.attributes.updated_on`). Differing statement logs set
`statements_volatile`, a differing number of schema queries `schema_queries_volatile`. That number depends on which
tests ran before (a loaded schema stays loaded) and on threads that race for it, so a test without the mark can still get it in the next recording. A test whose outcome differs is `flaky`; a test seen in only one
run is `unstable`. In fixtures, `volatile_columns` lists columns that differ between two
loads (the timestamps Rails fills at load time).

## Caveats

- **MySQL is not a target (owner decision D31).** `traces/mysql/` (89 files; the
  run was stopped partway) and `schema/mysql.sql` are kept as-is but are **unused**,
  unmaintained, and left out of `TRACES.sha256`. Do not consume them.
- `mysql2` 0.5.6 does not build here (no libmysqlclient headers). MySQL is recorded
  with Rails' other MySQL adapter, `trilogy` (`ARCONN=trilogy`). Output dir is `mysql`.
- Arel files cannot run one per process (`NameError Arel::Nodes::ActiveModel`), so
  the whole Arel suite runs in one process, as `rake test:arel` does. Tests are split
  back per file by source location.
- `arel/visitors/to_sql_test.rb` "should visit_BigDecimal" fails in Rails itself on
  this Ruby/bigdecimal (expected "2.14", got "0.214e1"). It is recorded as `fail`.
- `railties` is a dependency only because `active_support/testing/autorun` loads
  `minitest/rails_plugin`.
- `schema/` holds the `arunit` schema plus four tables of Rails' second test database
  (`arunit2`): `courses`, `colleges`, `professors`, `courses_professors` (D208). `bin/dump.rb`
  reads them back from the arunit2 connection (SQLite: `sqlite_master`; PostgreSQL: Rails'
  `structure_dump` limited to those tables and their sequences) and appends them after the main
  DDL. arunit2's second `dogs` (`OtherDog`) is left out: the main database already has a `dogs`
  table of another shape and both are loaded into one schema, so the two would clash. Fixtures,
  traces and `schema/mysql.sql` are unchanged.
- Fixture sets that do not load alone are recorded in `_index.json` with their error:
  sets whose table comes from `set_fixture_class` or a test-local mapping, and sets
  that exist to test fixture errors (`naked/yml/*`, `primary_key_error`, ...).
  12 model files fail to load outside their tests (the `*_destroy_async` models,
  `raises_*`, ...); the dump log lists them.

## Counts

`ruby bin/stats.rb` on this tree. "passed" excludes skips. "volatile" counts recorded
items marked volatile; "opaque" counts items holding an `__opaque` value.

| area | files | tests ran | passed in Rails | skipped | flaky/unstable | assertions | volatile | opaque |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| arel (compiles; 446 tests produced SQL) | 59 | 772 | 771 | 0 | 0 | 1099 | 12 | 0 |
| activemodel | 58 | 1100 | 1100 | 0 | 0 | 3380 | 9 | 3 |
| sqlite / adapters | 48 | 567 | 555 | 12 | 0 | 2593 | 22 | 152 |
| sqlite / associations | 32 | 2313 | 2312 | 1 | 0 | 5627 | 322 | 24 |
| sqlite / attributes | 29 | 641 | 640 | 1 | 0 | 1731 | 98 | 67 |
| sqlite / callbacks | 4 | 94 | 94 | 0 | 0 | 185 | 12 | 1 |
| sqlite / encryption | 29 | 218 | 218 | 0 | 0 | 908 | 428 | 22 |
| sqlite / fixtures | 7 | 396 | 384 | 12 | 0 | 1403 | 82 | 141 |
| sqlite / migrations | 32 | 841 | 830 | 11 | 0 | 2584 | 39 | 21 |
| sqlite / misc | 19 | 443 | 442 | 1 | 0 | 963 | 127 | 16 |
| sqlite / persistence | 18 | 692 | 688 | 4 | 0 | 1851 | 224 | 7 |
| sqlite / querying | 41 | 2069 | 2067 | 2 | 0 | 4541 | 328 | 65 |
| sqlite / serialization | 9 | 118 | 118 | 0 | 0 | 273 | 10 | 0 |
| sqlite / transactions | 3 | 128 | 128 | 0 | 0 | 377 | 13 | 8 |
| sqlite / validations | 9 | 142 | 141 | 1 | 0 | 342 | 5 | 0 |
| **sqlite total** | 280 | 8662 | 8617 | 45 | 0 | 23378 | 1710 | 524 |
| postgres / adapters | 89 | 1099 | 1097 | 0 | 0 | 4045 | 77 | 203 |
| postgres / associations | 32 | 2313 | 2313 | 0 | 0 | 5631 | 343 | 24 |
| postgres / attributes | 29 | 651 | 650 | 1 | 0 | 1764 | 103 | 67 |
| postgres / callbacks | 4 | 94 | 94 | 0 | 0 | 185 | 5 | 1 |
| postgres / encryption | 29 | 218 | 218 | 0 | 0 | 908 | 452 | 22 |
| postgres / fixtures | 7 | 402 | 392 | 10 | 0 | 1440 | 81 | 144 |
| postgres / migrations | 32 | 983 | 980 | 3 | 0 | 3060 | 15 | 23 |
| postgres / misc | 19 | 442 | 439 | 3 | 0 | 959 | 129 | 17 |
| postgres / persistence | 18 | 703 | 699 | 4 | 0 | 1874 | 230 | 7 |
| postgres / querying | 41 | 2074 | 2071 | 3 | 0 | 4554 | 334 | 56 |
| postgres / serialization | 9 | 149 | 149 | 0 | 0 | 332 | 11 | 0 |
| postgres / transactions | 3 | 150 | 150 | 0 | 0 | 443 | 9 | 9 |
| postgres / validations | 9 | 143 | 143 | 0 | 0 | 345 | 5 | 0 |
| **postgres total** | 321 | 9421 | 9395 | 24 | 0 | 25540 | 1794 | 573 |

No SQLite test fails. The two PostgreSQL tests that do not pass are `test_optimizer_hints` and
`test_optimizer_hints_is_sanitized` in `adapters/postgresql/optimizer_hints_test.rb`: PostgreSQL 18
prints another EXPLAIN than they expect.

Sizes (uncompressed): traces/arel 2.0M, traces/am 2.3M, traces/sqlite 38M, traces/sqlite-rev 1.4M, traces/postgres 64M,
schema/ 396K, fixtures/ 12M.

Fixtures: 149 sets. 116 load alone on SQLite; 33 record an error in `_index.json`.
