# Ruby oracle (unit O1)

Expected values for the conformance suite, recorded by running Rails' own
ActiveRecord and Arel tests against the pinned Rails release (PLAN §5.1–5.4,
D3–D6). Nothing in `traces/`, `schema/` or `fixtures/` is written by hand: every
value comes from a Rails process.

## Pin

`RAILS_PIN`: rails tag v8.1.4.1, SHA 3f290b759c8e2ffe7c257951b1255740751355e4.
The Rails tree is not vendored. Clone it at that SHA and pass it as `RAILS_DIR`.
Ruby 3.3.6. Gems are pinned in `Gemfile` / `Gemfile.lock` and installed with
`bundle config set --local path vendor/bundle && bundle install`.

## Regenerating

```sh
export RAILS_DIR=/path/to/rails-8.1.4.1
export ORM_PG_URL=postgres://orm:orm@localhost/orm_test        # role must be able to CREATE/DROP DATABASE
export ORM_MYSQL_URL=mysql://root:orm@127.0.0.1:3306/orm_test
./record_arel.sh                 # traces/arel/
./record_all.sh sqlite3 4        # traces/sqlite/   (4 parallel workers)
./record_all.sh postgresql 4     # traces/postgres/
./record_all.sh trilogy 4        # traces/mysql/   (UNUSED, see below)
./dump.sh                        # schema/*.sql (all three) + fixtures/ (from SQLite)
ruby bin/inscope.rb $RAILS_DIR/activerecord > inscope.tsv   # only if the scope rules change
ruby bin/stats.rb                # the counts table below
bin/checksum.sh                  # TRACES.sha256
```

One file: `bin/record_file.sh <adapter> test/cases/finder_test.rb`. Only
`ruby -Itest` on Rails' test files is executed (D5); no Rails `bin/` or rake
task is run. Scratch output (logs, per-run traces, SQLite files) goes to
`scratch/` (git-ignored). Locale must be UTF-8; the scripts set `LANG=C.UTF-8`.

## Files

| Path | What |
|---|---|
| `Gemfile`, `Gemfile.lock`, `RAILS_PIN` | the pin |
| `inscope.tsv` | `area<TAB>test file`: the 138 in-scope AR test files (7 areas, regexes ported from `research/orm-eval/activerecord/testcount/classify.py`) |
| `lib/oracle_common.rb` | test tracking, the fixed serializer, trace writing |
| `lib/arel_recorder.rb` | Arel hook: SQL from the test's own visitor and from the PostgreSQL, MySQL and SQLite visitors |
| `lib/ar_recorder.rb` | Minitest assertion hook plus the `sql.active_record` statement log |
| `bin/run_arel.rb`, `bin/run_ar.rb` | process entry points (load Rails' test helper, the recorder, the test file) |
| `bin/record_file.sh`, `bin/record_all.rb`, `record_all.sh`, `record_arel.sh` | drivers: fresh DB per run, two runs, merge |
| `bin/fresh_db.rb` | drops/creates the per-worker databases |
| `bin/merge_runs.rb`, `bin/merge_fixtures.rb` | stability pass (volatile marking) |
| `bin/dump.rb`, `dump.sh` | schema DDL and fixture rows |
| `bin/stats.rb`, `bin/checksum.sh` | counts, `TRACES.sha256` |
| `config/arconfig.yml.erb` | Rails test `config.yml` for the three adapters (rendered per worker) |
| `traces/arel/**.json` | one per Arel test file |
| `traces/{sqlite,postgres,mysql}/**.json` | one per AR test file, path mirrors `test/cases/` |
| `schema/{sqlite,postgres,mysql}.sql` | DDL of the Rails test schema (`schema.rb` + the adapter's specific schema), read back from the DB |
| `fixtures/<set>.json`, `fixtures/_index.json` | every fixture set loaded alone on SQLite; `/` in set names becomes `__` |
| `TRACES.sha256` | sha256 of every file under traces/, schema/, fixtures/ |

## Trace format

Top level: `file`, `ruby`, `activerecord`, `kind` (`arel`/`activerecord`),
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
  `assert_difference`), `passed`, `opaque`, `failure`/`error`, `statements[]`
  (`{sql, name, binds?, cached?}` since the previous assertion; SCHEMA queries are only
  counted in `schema_queries`). Tests also carry `trailing_statements`.

Serializer (`Oracle.ser`): scalars pass through. Times become UTC ISO-8601 (µs).
Tagged objects: `__sym`, `__decimal`, `__rational`, `__float` (non-finite),
`__set`, `__range`, `__class`, `__regexp`, `__proc` (line), `__exception`,
`__duration`, `__record` (+attributes), `__relation` (records if loaded, else
`unloaded_sql`; the recorder never loads a relation), `__result`, `__errors`,
`__reflection`, `__ipaddr`, `__binary` (base64). Anything else is
`{"__opaque": Class}` and the assertion gets `opaque: true`.

Stability: every file is recorded twice (seed 1 and seed 2, 2 s apart, fresh DB
each time). An item whose value differs between the runs gets `volatile: true` and
`volatile_paths` (e.g. `value.attributes.updated_at`). Differing statement logs set
`statements_volatile`. A test whose outcome differs is `flaky`; a test seen in only one
run is `unstable`. In fixtures, `volatile_columns` lists columns that differ between two
loads (the timestamps Rails fills at load time).

## Caveats

- **MySQL is not a target (owner decision D31).** `traces/mysql/` (89 of 138 files; the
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
| arel (compiles; 446 tests produced SQL) | 59 | 772 | 771 | 0 | 0 | 480 | 6 | 0 |
| sqlite / associations | 32 | 2313 | 2312 | 1 | 0 | 5627 | 325 | 28 |
| sqlite / callbacks | 4 | 94 | 94 | 0 | 0 | 185 | 12 | 1 |
| sqlite / migrations | 32 | 841 | 826 | 11 | 3 | 2582 | 45 | 30 |
| sqlite / persistence | 17 | 618 | 614 | 4 | 0 | 1682 | 201 | 8 |
| sqlite / querying | 41 | 2069 | 2067 | 2 | 0 | 4541 | 329 | 104 |
| sqlite / transactions | 3 | 128 | 128 | 0 | 0 | 377 | 13 | 15 |
| sqlite / validations | 9 | 142 | 141 | 1 | 0 | 342 | 5 | 0 |
| **sqlite total** | 138 | 6205 | 6182 | 19 | 3 | 15336 | 930 | 186 |
| postgres / associations | 32 | 2313 | 2313 | 0 | 0 | 5631 | 627 | 28 |
| postgres / callbacks | 4 | 94 | 94 | 0 | 0 | 185 | 13 | 1 |
| postgres / migrations | 32 | 983 | 980 | 3 | 0 | 3060 | 15 | 48 |
| postgres / persistence | 17 | 629 | 625 | 4 | 0 | 1705 | 216 | 8 |
| postgres / querying | 41 | 2074 | 2071 | 3 | 0 | 4554 | 374 | 95 |
| postgres / transactions | 3 | 150 | 150 | 0 | 0 | 443 | 11 | 16 |
| postgres / validations | 9 | 143 | 143 | 0 | 0 | 345 | 5 | 0 |
| **postgres total** | 138 | 6386 | 6376 | 10 | 0 | 15923 | 1261 | 196 |

The non-passing SQLite tests are in `tasks/database_tasks_test.rb`. That file fails in
Rails on seed 1 only (3 tests are `flaky`) and has 1 error on both seeds.

Sizes (uncompressed): traces/arel 752K, traces/sqlite 28M, traces/postgres 44M,
schema/ 392K (sqlite.sql 46K, postgres.sql 260K), fixtures/ 12M. That is under the
100 MB threshold, so nothing is gzipped.

Fixtures: 149 sets. 116 load alone on SQLite; 33 record an error in `_index.json`.
