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
./record_all.sh trilogy 4        # traces/mysql/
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

- `mysql2` 0.5.6 does not build here (no libmysqlclient headers). MySQL is recorded
  with Rails' other MySQL adapter, `trilogy` (`ARCONN=trilogy`). Output dir is `mysql`.
- Arel files cannot run one per process (`NameError Arel::Nodes::ActiveModel`), so
  the whole Arel suite runs in one process, as `rake test:arel` does. Tests are split
  back per file by source location.
- `arel/visitors/to_sql_test.rb` "should visit_BigDecimal" fails in Rails itself on
  this Ruby/bigdecimal (expected "2.14", got "0.214e1"). It is recorded as `fail`.
- `railties` is a dependency only because `active_support/testing/autorun` loads
  `minitest/rails_plugin`.
- Only the `arunit` schema is dumped, not `arunit2` (`schema/` covers what the main
  connection holds).
- Fixture sets that do not load alone are recorded in `_index.json` with their error:
  sets whose table comes from `set_fixture_class` or a test-local mapping, and sets
  that exist to test fixture errors (`naked/yml/*`, `primary_key_error`, ...).
  12 model files fail to load outside their tests (the `*_destroy_async` models,
  `raises_*`, ...); the dump log lists them.

## Counts
