# Rails-parity audit of past decisions (unit XD, D1835)

Scope: DECISIONS.md rows D1700 and up (93 rows, all test-mapping or driver work: no Rails-contradicting
claim except the ones below), plus every decision file or SPEC/guide passage that says "deviat",
"differs from Rails", "Rails does not", "kept because", "simplif", "extension". Rails source:
`/home/user/orm-ext/rails-8.1.4.1/activerecord` (paths below are relative to it).
Justified = Rust-forced (D61, D66, D87 lists: typed API, no ambient state, no object identity).
A design preference ("a key column should be checked by the database", "one migration, one schema")
is not Rust-forced.

| decision | claim | Rails says (file:line) | verdict | action |
|---|---|---|---|---|
| D2017 | `t.remove_if_exists(name)` and column `.if_not_exists()` inside `change_table` | `Table#remove` calls `raise_on_if_exist_options` and raises ArgumentError "Option if_exists will be ignored" (`lib/active_record/connection_adapters/abstract/schema_definitions.rb:821-823`, helper `946-960`); same for `column` (`722-723`); tests `test/cases/migration/change_table_test.rb:393-406` | unjustified | remove both; see D1835 |
| D2017/D229 | `.if_not_exists()` / `.if_exists()` on index, foreign key, reference and timestamps builders used inside `change_table` | the same guard on `index` (748), `timestamps` (778), `change` (789), `remove_index` (834), `references` (863), `remove_references` (877), `foreign_key` (891), `remove_foreign_key` (902); `Schema::add_index` / `add_reference` keep the option (`schema_statements.rb`) | unjustified in `change_table`; fine on `Schema::*` and `create_table` | `change_table` refuses the option (Error::Configuration naming Rails' sentence); D1835 |
| D1308 | `update_all` also sets `updated_at` (opt-out `.no_touch()`) | `Relation#update_all` is a bare UPDATE; only the lock column moves (`lib/active_record/relation.rb:602-642`, lock at 620-625); stamping is `touch_all` (`995-996`) | unjustified (the stamp is not Rust-forced; the lock bump matches) | `update_all` stops stamping; `touch_all` / explicit `updated_at` stays; D1835 |
| D74.3 (migrations.md "Differs from Rails") | `t.references` / `add_reference` add a foreign key by default | `ReferenceDefinition#initialize(.., foreign_key: false, ..)` (`schema_definitions.rb:207`); a key only with `foreign_key: true` (`232-233`, `246-247`) | unjustified | default becomes no constraint; `.foreign_key(true)` asks for one; D1835 |
| D263 (GAPS `sqlite-remove-column-keeps-index`) | `remove_column` drops every index on the column on SQLite too | SQLite `remove_column` rebuilds the table and `copy_table_indexes` keeps an index on the columns that remain, same name, unique and where kept (`lib/active_record/connection_adapters/sqlite3_adapter.rb:377-382`, `683-705`); PostgreSQL drops the whole index, as the Rails test says | unjustified ("one migration, one schema" is a preference) | SQLite rebuild keeps the narrowed index; D1835 |
| D696 | SQLite `LIKE` made case-sensitive (`PRAGMA case_sensitive_like = ON`) | SQLite adapter sets no such pragma: `LIKE` is ASCII case-insensitive there, case-sensitive on PostgreSQL (`sqlite3_adapter.rb` `DEFAULT_PRAGMAS` at `sqlite3_adapter.rb:111-118` has no `case_sensitive_like`) | unjustified, **not changed**: flips every `like` result on SQLite apps; needs owner call | listed in D1835 as open |
| D1176 | SQLite rebuild reads the migrations' recorded catalog, not the live table | `alter_table` / `move_table` reflect the live table (`sqlite3_adapter.rb:593`, `626`) | partly justified (D72.5: `plan` works without a database); the raw-SQL-table failure is a missing live fallback | open; D1835 |
| D2019 (coordinator) | `remove_column` of an unknown column skipped the rebuild | `remove_column` always rebuilds (`sqlite3_adapter.rb:377`) | already fixed by the coordinator | none |
| D759 (coordinator) | `Model::delete` borrowed the record | Rails `destroy` freezes the record; typed form consumes it | already fixed by the coordinator | none |
| D216 | a nested savepoint block may repeat the parent's isolation | `SavepointTransaction` with an isolation always raises (`connection_adapters/abstract/transaction.rb:393-394`, `422-423`); a joined block with the same level is fine (`database_statements.rb:372-375`) | justified: Loco has only savepoint blocks, no join mode, so "same level" is Rails' join case | none |
| D209 | `before_remove` returning `Err` aborts the owner delete (Rails `throw :abort` skips that child) | `throw :abort` in a remove callback skips that record and the owner's destroy goes on (`associations/collection_association.rb` `remove_records`) | justified (a typed callback returns `Result`, D87-style) | none |
| D914 | `validate_*` record a no-op inverse | `validate_*` are not in `ReversibleAndIrreversibleMethods` (`migration/command_recorder.rb:50-65`); the recorder executes them in place | matches | none |
| D629 | client timeout reports `ConnectionLost` | adapter-specific error classes | justified (error taxonomy) | none |
| D1982 | NaN reassignment not dirty; PG NaN/Infinity defaults | `numbers_test`, `quoting_test` | matches | none |
| D231, D248, D449e | unordered link binds sorted; owner-scoped preload is one statement per owner | Rails batches equal scopes (`associations/preloader/batch.rb`, `LoaderQuery#eql?`) | justified (a scope is a closure, equality undecidable); same rows | none |
| D404 / guide querying §150 | JSON time format is opt-in; default is RFC 3339 full precision, not Rails' `.000Z` | `ActiveSupport::TimeWithZone#as_json` (3 digits) | unjustified, **not changed**: it is the wire format of every response | listed in D1835 as open |
| SPEC §12 #23 | columns NOT NULL by default | nullable by default | justified (`T` vs `Option<T>`) | none |
| SPEC §12 #10 | one-statement write sends no BEGIN | `save` wraps in a transaction | justified (D87) | none |
| SPEC §12 #16, #31 | 5 hooks; `suppress` returns `Err(Suppressed)` | 19 callbacks; `suppress` returns true | justified (typed write returns the row it wrote) | none |
| D1700-D2044 (other 90 rows) | test mapping, audits, driver and tooling | n/a | no Rails-contradicting claim | none |
