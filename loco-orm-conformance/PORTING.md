# Porting a Rails test

The conformance suite ports Rails' own Active Record, Arel and Active Model tests (PLAN §4.5,
§5). Each port asks loco-orm the same question the Rails test asked. The
oracle then compares the answer with what Rails actually produced, which is
recorded in `oracle/traces/`. A port never writes an expected value by hand.

## Where a port goes

- **Binary:** one per area: `tests/<area>/main.rs`. The areas are
  `arel associations callbacks migrations persistence querying transactions
  validations`, `misc` (connection handling, roles, shards, scopes and what fits no other area) and `adapters` (D2909: `adapter_test.rb`, `adapters/postgresql/*`, `adapters/sqlite3/*`, modules named
  `postgresql__<file>`, `sqlite3__<file>`, `adapter_test`).
  ActiveModel has five, `am_*`; see [ActiveModel](#activemodel).
- **Module:** one per Rails file, named after the manifest id prefix. For
  example, `calculations_test.rb` has ids `calculations__…`, so its module is
  `mod calculations`. Before its first port a module is declared inline as
  `mod calculations {}`. When you port its first test, replace that with
  `mod calculations;` and create `tests/<area>/calculations.rs`.
- **Test:** one `#[tokio::test]` per manifest row. The fn name **is** the
  manifest id (`calculations__test_count_with_column_parameter`), and the
  oracle finds the trace through it.
- **Not a port:** a test of behaviour that no Rails test covers goes to `loco-orm/tests/own/<area>`,
  with plain assertions. The area's binary mounts it as `mod own`.

## The template

```rust
//! `calculations_test.rb`.
use loco_orm_conformance::models::Account;
use loco_orm_conformance::prelude::*;

/// `fixtures :companies, :accounts` (`calculations_test.rb:32`).
const FIXTURES: &[&str] = &["companies", "accounts"];

#[tokio::test]
async fn calculations__test_count_with_column_parameter() {
    let cx = Cx::new(FIXTURES).await;          // Active Record test with its fixtures
    let tx = cx.tx().await;                     // run everything on `&tx`
    let (n, sql) = capture(Account::query().select(count_of(Account::firm_id)).all(&tx)).await;
    let n = n.map(|v| v.into_iter().next());
    check("L703", &n);                          // value
    check_sql("L703", &sql);                    // and the SQL Rails sent
}
```

An Arel test uses `Cx::arel()` instead of `Cx::new(...)`. It runs on `cx.db()`
against the portable `users`/`products` tables in `src/arel_schema.sql`, with
models in `src/arel.rs`.

## Pieces

| | |
|---|---|
| `Cx::new(&[..])` | Holds the per-test lock and opens a fresh database. On SQLite this is an in-memory DB with the schema and the named fixture sets. On Postgres it is a per-process clone of the schema template. Copy the fixture list from the Rails class's `fixtures` line. |
| `cx.tx()` | The transaction a test works in. On Postgres the fixtures are loaded inside it and it is rolled back on drop. |
| `Cx::arel()` | An Arel test. |
| `models::*` | Generated skeletons, one per Rails table (`tools/gen_schema.py`). Regenerate them rather than editing. |
| `check(key, &v)` | `v` must equal Rails' value after Ruby-rule serialisation (`src/ser.rs`). It covers values, `Result`s, `Vec`s, tuples and models. |
| `check_errors(key, &r)` | `r` (a `ValidationErrors`, or what `validate()` returned) must hold the failures Rails held: attribute, type and message, in order. ActiveModel only. |
| `check_err(key, &r)` | `r` must be the error Rails raised. Class names map through `oracle/mappings.toml` and `oracle/mappings.d/*.toml`. |
| `capture(fut)` | Runs `fut` and returns `(output, Sql)` with every statement it sent; transaction control is left out. Use `.nth(i)` when there are several. |
| `check_sql(key, &sql)` | Compares after §5.4 normalisation (case, quoting, whitespace, placeholder style). For Arel, a Rails fragment matches when it is contained in the statement. |

**Keys** are `"L<line>"`: the line of the assertion in the Rails file. Within
one test the occurrence is counted automatically. Write `"L<line>#<n>"` to pick
the n-th occurrence explicitly (from 0).

## When the SQL differs for a known reason

Add an entry to a file of your own in `manifest/sql-equivalences.d/` with one of the closed
reasons: `redundant-parentheses`, `explicit-as`, `explicit-asc`,
`bind-vs-literal`, (D74) `star-vs-columns`, `not-equal-spelling` and
`result-type-cast`, (D79) `unqualified-column` and `exists-select-list`, (D89) `count-derived-table`, or (D92) `outer-join-spelling`. The oracle re-checks that reason structurally on every run.
An entry that no longer holds is a failure, not a silent pass.

The reason compares texts. `tools/equiv_replay.py` runs them (D3946): both sides of every entry, on rows with
duplicates, NULLs and near misses, on both databases, and they must return the same rows and values. Its head
comment has the two commands. Run it when you add an entry. If the two results differ, it is not an equivalence:
fix loco-orm, or make the port a `known_gap`.

- `star-vs-columns`: Rails' `*` (directly after `SELECT`) or `"t".*` matches
  only the full column list of that table, in schema order (`arel_schema.sql`
  for arel, `schema/columns.tsv` otherwise).
- `not-equal-spelling`: `!=` and `<>` fold; the entry must actually use it.
- `result-type-cast`: loco-orm's `CAST(<agg>(args) AS <type>)` is Rails'
  `<agg>(args)` for SUM/AVG/MIN/MAX/COUNT, with identical args and the declared
  result type (COUNT `BIGINT`, AVG `DOUBLE PRECISION`, SUM/MIN/MAX by column).
- `unqualified-column`: a bare name in a Rails select list (`SELECT id FROM
  "users"`) is that table's column as loco-orm qualifies it, only when the
  select reads exactly one schema table, with no join, and the table has it.
- `exists-select-list`: the select list of an `EXISTS (SELECT … FROM …)`
  subquery is not compared (`*` against `1`); everything from `FROM` on is.
- `outer-join-spelling`: Rails' `LEFT OUTER JOIN` is loco-orm's `LEFT JOIN`; the
  `OUTER` word is the only difference.
- `count-derived-table`: Rails' `SELECT COUNT(*) FROM (SELECT 1 AS one FROM …)
  subquery_for_count` is loco-orm's derived-table count; only the inner select
  list (dropped for `COUNT(*)`; kept, with the counted alias renamed, for
  `COUNT(col)`) and the derived alias are not compared. DISTINCT, filter,
  LIMIT and OFFSET (SQLite's `LIMIT -1` is a bound `?`) must agree.

## Skips and perturbation

- **Volatile or opaque values:** Rails records clocks, random ids and similar
  values as volatile or opaque. `check` on such a value prints
  `oracle: SKIP` and does not count as a check. A test whose checks were all
  skips is reported as *skipped* in `ORACLE_REPORT`, not as passed.
- **Perturbation:** `ORACLE_PERTURB=1` corrupts every expected value. A port
  that still passes under it is hollow, and KPI 4 counts it.
- **Minimum:** every port must make at least one check or skip.
- **Dialect gates:** never write `if Dialect::current() ... { return; }`; the
  oracle cannot see it, and `oracle_lint.py` rejects it. Use
  `if rails_skipped() { return; }` when Rails did not run the test on this
  dialect (its trace says `skip`, or only another dialect's trace has it).
  Use `if known_gap(Dialect::Sqlite, "<slug>") { return; }` when Rails ran
  it and loco-orm cannot yet pass it. The slug must have a row in
  `research/orm-eval/state/GAPS-PP.md` or in a file of `research/orm-eval/state/gaps/`, and the KPIs count the test as not
  passing.
  Put either call first in the test, before `Mig::new()` or any query: a
  test that returns without one oracle call panics.
- **One scratch database per test:** a second `Mig::new()` in the same test
  waits for the first one's lock forever. Reuse the one you have.
- **PostgreSQL state persists between tests** in the shared Arel schema: a
  port that inserts rows deletes them before and after.

## When loco-orm cannot express the test

- Leave the manifest row's `status` as it is; triage owns it.
- Port only what is expressible, and say in a comment what was left out. For
  example, `sum_field_with_conditions` checks the value but not the SQL,
  because loco-orm has no raw SQL conditions.

## Worked examples: migrations

A schema-changing test starts with `let mut m = Mig::new().await;` (`src/mig.rs`)
instead of `Cx::new`. `m.apply(|s| …)` runs one migration step on a scratch
database, and `m.catalog()` reads the schema back with raw sqlx
(`src/catalog.rs`, D66.1). A test that only records operations uses `Cx::new(&[])`
and `loco_orm::migrate::Schema` directly. Compile-fail rows go in
`tests/ui/mig_<manifest id>.rs` (`tests/ui.rs`).

- `migration__change_schema__test_create_table_with_defaults`: loco-orm columns
  are NOT NULL and `create_table` adds no `id`. Write `t.id()` and `.null()`, or
  the table is not Rails' table.
- `migration__change_table__test_index_creates_index_with_options`: the
  `Minitest::Mock` is the recorded op list (`mig::Mock`). An index is described
  by its *name* (`add_index delete_me.index_delete_me_on_bar`), not by its columns.
- `migration__command_recorder__test_invert_create_table`: an inverted op keeps
  the original target, and `mig::command` turns `"drop_table x"` into
  `[:drop_table, [:x], nil]`. Rows that need the inverse's arguments are gaps.
- `migration__columns__test_rename_column_preserves_default_value_not_null`:
  `column.default` is text without quotes or a cast. `catalog::Column::default`
  strips them; a boolean default goes through `default_bool()`.
- `migration__foreign_key__test_add_foreign_key_inferes_column`: loco-orm's
  `references` always adds a foreign key. Where Rails' setup has none, write
  `bigint(..).index()`, or the test sees two keys.
- `migrator__test_migrator_one_down`: the `sensors` log is the runner's
  `Vec<Applied>` (`mig::calls`). `apply` keeps a cumulative list, because the
  SQLite rebuild replays every earlier migration.

## Worked examples: arel

An Arel test compiles one node and records its `to_sql`. A port builds the
same query on the `users`/`products` models (`src/arel.rs`), runs it on
`cx.db()` under `capture`, and passes the captured statement to `check_sql`.
The key is the line of the compile. Matching uses the driver's statement, not
`Query::to_sql`: that also leaves binds as placeholders, and writes have no
`to_sql`.

- `arel__attributes__attribute__test_lteq_any_should_generate_ors_in_sql`:
  Rails puts `(a OR b)` in parentheses and inlines `1`; loco-orm does neither.
  Reasons compose with `+`: `redundant-parentheses+bind-vs-literal`.
- `arel__visitors__to_sql__test_the_to_sql_visitor_nodes_notin_can_handle_two_dot_ranges`:
  a recorded fragment (`("users"."id" < 1 OR …)`) needs an equivalence, which
  is then checked against every window of the statement. A leading `(` alone
  does not make it a statement; `( SELECT …` does.
- `arel__attributes__attribute__test_not_in_can_be_constructed_with_a_union`:
  the set-operation parentheses differ per dialect (`UNION (SELECT …)` on
  PostgreSQL), so it needs one `sqlite` entry and one `postgres` entry.
- `arel__attributes__math__test_maximum_should_be_compatible_with_math_operator`:
  a `#{…}` row expands to one Rails test per value, all on one line. The oracle
  serves their compiles in order, so the first `"L25"` is `*` and the second
  is `/`.
- `arel__visitors__postgres__test_locking_defaults_to_for_update`: `for_update`
  exists on `Query`, not on `Select`. On SQLite, Arel records `""` and loco-orm
  returns `Unsupported`, so the check skips and the result is not unwrapped.
  Perturbed, the check fails anyway.
- `arel__visitors__to_sql__test_the_to_sql_visitor_should_escape_limit`: a
  compile-fail row is `tests/ui/<manifest id>.rs` (`arel_*` in `tests/ui.rs`).
  `limit("omg")` gives a bare "mismatched types"; `limit("omg".into())` makes
  the first error line name `u64`.

Rows whose Rails SQL projects nothing (`SELECT FROM`) are na(R12), D66.
Still not portable: `between`, which renders `>= ? AND <= ?`, and
`SUM`/`AVG` over key columns (`Id` is not `Summable`). These are listed in
`research/orm-eval/state/GAPS-PP.md`.

## Worked examples: persistence

`tests/persistence/{persistence,insert_all,locking,timestamp}.rs` and
`tests/transactions/transactions.rs` are the first ports of the write path.

- **No `save`.** Rails `topic.approved = true; topic.save` is
  `topic.change().set(Topic::approved, true).update(&tx)`, which returns the stored row; a new
  record is `Topic::new().set(Topic::title, ..).create(&tx)`. Where Rails then reads the in-memory
  object, keep the row `update` returned (or `reload`); where it re-finds, `find`.
  `update_columns`, `update_column` and `update!` are the same call (no hooks to skip).
- **`assert_difference "X.count", n`** is a count before and after; `check` the
  difference as `i64`. `assert_no_difference` is the same with `0`.
- **Predicate kinds record differently.** `assert_predicate` / `refute_predicate`
  record `true` (the assertion held), so check the bool asserted (`!approved` for a
  `refute_predicate`). Plain `refute x` / `assert_not x` record the value of `x`
  itself (`false`), so check `x`, not its negation.
- **Rows with no recorded key.** Only lines the trace recorded can be checked (a
  guessed `L598` panics). List them with `scratchpad`-style `raw.py` or read
  `oracle/traces/<dialect>/<file>.json`; `assert_raise` lines are `check_err`.
- **Transaction blocks.** The fixture transaction is non-joinable, so Rails'
  `Topic.transaction do` is `tx.transaction(..)` (a savepoint of `cx.tx()`); a nested
  block without `requires_new:` joins, so reuse the handle; `requires_new: true` is a
  second `transaction`. `raise` is `Err` of a small local error enum with
  `From<Error>`; `raise ActiveRecord::Rollback` is `sp.set_rollback_only()`. A helper
  that writes takes `&impl Primary`, one that only reads takes `&impl Executor`.
- **Models.** The generated skeleton cannot be used for `accounts` on SQLite (a
  64-character column) or `minivans` (no key); `src/ar.rs` holds hand-written
  replacements. Only a field named `created_at` / `updated_at` is timestamp-managed.
- **Gaps.** `known_gap(OracleDialect::Sqlite, "slug")` first in the test, one call per
  dialect; a row of GAPS-PP.md carries the slug. A `known_gap` test passes under
  `ORACLE_PERTURB`, a real port must fail.
- **Missing for AR-fixture ports:** a list of which fixture tables lack a skeleton
  model, a way to name a manifest id containing `!` / `?` (`test_insert!` is
  `insert_all__test_insert_2`), and a note that `Cx::new` with an unknown or empty
  fixture set fails with `no such table:`.

## Worked examples: querying

`tests/querying/calculations.rs` is the first port of the read path.

- **One aggregate path.** `Account.sum(:credit_limit)` is
  `Account::query().select(sum(Account::credit_limit)).one(&tx)` inside
  `capture(..)`, then `check(key, &v)` and `check_sql(key, &sql)`. Rails wraps SUM in
  no CAST and loco-orm does (`Option<i64>` in, `Option<i64>` out on both dialects):
  that is one `result-type-cast` row in `manifest/sql-equivalences.toml` per dialect.
  `average` returns `f64`, not Decimal, so the value of a Decimal average is a gap.
- **A grouped hash.** `Account.group(:firm_id).sum(:credit_limit)` is
  `.group_by(Account::firm_id).select((Account::firm_id, sum(..))).all(&tx)`; check
  it with `grouped::map` (Ruby `inspect` keys: `nil`, `1`, `"[1, 2]"`). The select
  list aliases differ from Rails', so the SQL is not compared. `assert_includes
  c.keys, k` records the whole key list in the database's order, so use
  `check_unordered` (both sides compared as sets), never a Rust sort.
- **SQL asserted by regexp.** `assert_match(/LIMIT/, sql)` records the statement text,
  which loco-orm spells with a different derived table. Check what the test is
  about instead: the number of statements (`sql.statements.len()`, which is also
  what `assert_no_queries` records) and, where the shape agrees, `check_sql`.
- **Writes before the read.** Setup `INSERT`s differ in their `RETURNING` list, so
  `check_sql` on such a test fails on the statement count; check the value only and
  say so in a comment. `Account.delete_all` is `.all_rows().delete_all(&tx)`.

- **Ranked finders.** `Topic.second` / `third_to_last` are `Topic::query().nth(1, &tx)` /
  `.nth_last(2, &tx)`; Rails' `limit(1).second` is `Topic::query().limit(1).nth(1, ..)`
  (a window, so `None`). `take` has no verb: `.limit(1).all`, first element. A
  `first!` / `take!` row records `assert_nothing_raised true`, so port it as
  `check(key, &found.is_ok())` with `.first(..).await.required()`; the key is the line
  of the `assert_nothing_raised` block, not of the finder (look it up in the trace).
- **Whole-record values.** Where the trace holds a whole `Topic`, the comparison
  covers `content` (a YAML-serialized column) and STI `type`; the skeleton model
  differs, so these rows are `known_gap(.., "serialized-attribute")`. Rows that
  record a title or `nil` pass.
- **Empty `IN`.** `Topic::id.in_list([] as [Id<Topic>; 0])` sends no SQL: port
  `assert_queries_count(0)` as `check(key, &sql.statements.len())`.

- **Association models.** `ar::assoc` holds Rails' `Company`, `Account`, `Post`,
  `Comment`, `Author`, `Developer`, `Project` with their associations. Rails'
  `joins(:comments)` is `.join(Post::comments)` (`left_join` for `left_joins`);
  `where(post_id: david.posts)` is `Comment::post_id.in_query(david.related(Author::posts)
  .select(Post::id))`. `includes` is the explicit `.with(rel)`. `through` and the other
  relation options the macro rejects are gaps, not workarounds.
- **The fixture lookup is a statement.** `companies(:x)` / `authors(:david)` is a
  `SELECT` inside the recorded window: do the `find` inside `capture(async { .. })`.
  When the test counts queries, `check(key, &sql.statements.len().saturating_sub(1))`
  drops the lookup.
- **Sums over keys.** `Id<M>` is not summable or comparable with an integer: use
  `.raw()`. A left-joined target is `loco_orm::scope::Opt<T>`.
- **Value only.** Where the SQL differs for a reason with no closed name (a grouped
  aggregate's select order and aliases, raw fragments), `check` the value and say why
  in a comment. Use `check_unordered` for key lists.

## ActiveModel

`activemodel/test/cases` runs without a database, so there is one trace per file for both dialects,
in `oracle/traces/am/`. Manifest ids start with `am__`, and the rows are in `manifest/am/`. Rails' traces
hold every value, and also the errors each `valid?` left.

| binary | Rails files |
|---|---|
| `am_errors` | errors, naming, translation, conversion, model, API, lint, railtie, access |
| `am_attributes` | attributes, attribute sets, dirty tracking, attribute methods and assignment, normalization, callbacks |
| `am_validators_a` | length, numericality, comparison, acceptance, absence, presence, `validations_test` |
| `am_validators_b` | the other files of `validations/` |
| `am_types` | `type/*`, `type_test`, `secure_password_test`, serialization |

Every Rails file already has its module: `validations/length_validation_test.rb` is
`tests/am_validators_a/am__validations__length_validation.rs`. Edit that file, not `main.rs`.

**A class without a table.** Rails' tests use plain classes that include `ActiveModel::Validations`,
`ActiveModel::Attributes` and so on. loco-orm has no model kind for that. Write a `#[model]` with
`primary_key = none` and never query it: `new`, `set`, `validate`, `changes` and the rest do not touch
the database. An attribute is an `Option`, as it is nil until it is set.

```rust
/// `Topic.validates_length_of :title, maximum: 5`.
#[model(primary_key = none)]
struct TopicMaximum {
    #[validate(length(maximum = 5))]
    title: Option<String>,
}

#[tokio::test]
async fn am__validations__length_validation__test_validates_length_of_using_maximum() {
    let _cx = Cx::active_model().await;
    let t = TopicMaximum::new().set(TopicMaximum::title, "notvalid").validate();
    check_errors("L76", &t);        // the errors `valid?` left: attribute, type, message, order
    check("L76", &t.is_err());      // what the assertion itself compared
}
```

- **Rules are part of the struct.** A Rails test adds rules to `Topic` and clears them afterwards. Here
  each set of rules is a struct of its own, in the test file. Tests with the same rules share it.
- **`check_errors` with `check`.** `check_errors` reads the errors recorded at the line and does not count
  as an occurrence of it, so both can name the same key. Use both on every `valid?` / `invalid?`
  line: `check` alone does not notice a wrong message. It panics on a line without recorded errors.
- **`assert_predicate x, :invalid?`** records `true`, so check `&t.is_err()`. `refute_predicate x, :valid?`
  also records the value that makes it pass; look the line up in the trace when in doubt.
- **Symbols.** Rails answers `[:name]` where loco-orm answers names. Wrap them: `Sym::new(name)`. Error types are
  `ErrorKind::code()`, compared by `check_errors`.
- **Generated tests.** `validations/i18n_validation_test.rb` defines tests in a loop (`#{...}` in the row's
  `ruby`). Such a row serves the assertions of all of them: the n-th generated test is `"L<line>#<n>"`.
- **NULL.** The rules treat NULL as Rails treats nil: refused unless the rule says `allow_nil`
  (`length(maximum = n)` alone and `exclusion` accept it; `format` matches the empty text).
- **String ranges.** `inclusion = "aaa"..="bbb"` holds the strings Ruby's range lists: `"aab"`, not `"aaab"`.

**One file per group.** What would go into a shared file goes into a file named after the binary:

| what | where |
|---|---|
| Rails error class to loco-orm error | `oracle/mappings.d/<binary>.toml`, table `[exceptions]`. Two files may map a class only to the same error. Needs a decision, as `mappings.toml` does. |
| accepted SQL difference | `manifest/sql-equivalences.d/<binary>.toml` |
| gap named by `known_gap` | `research/orm-eval/state/gaps/<binary>.md`, same columns as `GAPS-PP.md` |
| decision | row in `research/orm-eval/state/DECISIONS.d/<binary>.md`, text in `decisions/D<number>.md` |

`SCOPE.md` counts the statuses of all rows and says what passed in the last full run. For a full run, set `ORACLE_REPORT`
to a file in a directory of its own for each database, then `scripts/orm/scope.py --run <dirs>`; the totals are kept in
`results.json`. Run `scripts/orm/scope.py` alone after changing a status; when two branches
changed it, run it again instead of merging the file by hand.

Worked examples, one per binary: `am__errors.rs`, `am__attributes_dirty.rs`,
`am__validations__length_validation.rs`, `am__validations__inclusion_validation.rs`, `am__type__integer.rs`.

## Running

```sh
scripts/orm/cargo.sh test -p loco-orm-conformance -- --test-threads=1           # sqlite
ORM_DIALECT=postgres ORM_PG_URL=postgres://orm:orm@localhost/orm_test \
  ORM_PG18_URL=postgres://orm:orm@localhost:5433/orm_test \
  scripts/orm/cargo.sh test -p loco-orm-conformance -- --test-threads=1
```

Without `ORM_DIALECT=postgres` the tests run on SQLite. `ORM_PG18_URL` is a PostgreSQL 18 server with `pg_hint_plan`: a
few rows need it, and without it they skip themselves, which libtest prints as `ok`.

`--test-threads=1` keeps the libtest thread name equal to the test name; the
per-test lock serialises tests anyway. `scripts/orm/verify.sh` runs both
dialects and the perturb pass with `ORACLE_REPORT` set.
