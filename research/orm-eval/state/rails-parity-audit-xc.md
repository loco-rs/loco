# Rails-parity audit of D1-D799 (unit XC, D1839)

Method: all 477 rows of D1-D799 in `DECISIONS.md` plus the 86 decision files in that range with a divergence phrase
("deviat", "instead of", "not built", "differs", "simplif", ...) were read; every behaviour claim that says Loco differs from
Rails was checked against `/home/user/orm-ext/rails-8.1.4.1/activerecord/lib`. Rows about process, corpora, KPIs, layering,
test ports and typed PG families (D960 line) carry no Rails claim and are skipped. D216 and D629 are also in XD's audit,
D209/D404/D696 in XD's, D1308/D1117 in XG's: not repeated. "Not built" items are tracked gaps in GAPS-PP (D205: never n/a), not parity claims.

| decision | claim | Rails says (file:line) | verdict | action |
|---|---|---|---|---|
| D146.2 | `HabtmOf::replace` links a repeated target once ("set semantics"); through proxy keeps the multiset | a habtm is a `has_many :through` (`associations/builder/has_and_belongs_to_many.rb`); `HasManyThroughAssociation#difference/intersection` count occurrences (`has_many_through_association.rb:177-197`), `test_replace_association_with_duplicates` adds a link per duplicate | unjustified (design preference) | **fixed**: habtm `replace([a, a])` adds a link per missing occurrence; `c2_features` pins 2 links. Surplus-duplicate removal (`[a,a]` -> `[a]`) is not built: `habtm_unlink` removes by key |
| D216.2 | PG connections always send `statement_timeout` 30 s and `lock_timeout` 5 s | no default timeouts; only `variables:` in database.yml (`postgresql_adapter.rb` `configure_connection`) | unjustified Loco-only default (SPEC §7.5 production-safety choice) | **not changed**: a default change is an owner ruling; opt out with `statement_timeout(None)` / `lock_timeout(None)`. Reported |
| D216.1 | SQLite refuses every isolation level | accepts `:read_uncommitted` when shared-cache mode is on, raises otherwise (`sqlite3/database_statements.rb:73-77`) | divergence, not Rust-forced; low value (shared cache is deprecated in SQLite) | not changed; recorded |
| D220.6 | `on_conflict(columns)` does not check that a unique index matches | `InsertAll#find_unique_index_for` raises `ArgumentError "No unique index found"` before sending (`insert_all.rb:149-166`) | justified in effect: PG and SQLite both reject the statement (`no unique or exclusion constraint matching the ON CONFLICT`) before any row is written; an error either way | none |
| D220.7 | reserved relation names omit `errors`, `save` | `dangerous_attribute_method?` refuses them (`attribute_methods.rb`) | justified (D61: they shadow nothing in a typed model) | none |
| D260 | `belongs_to` existence check is opt-in (`required`) | `belongs_to_required_by_default` is `nil`/false on `Base` (`core.rb:88`) and true only through `load_defaults 5.0`; `ActiveRecord.belongs_to_required_validates_foreign_key` is global | matches the library default; `required = always` is the typed form of the global flag (D61) | none |
| D189.3 | managed `created_at`/`updated_at` stamped before `before_create` | `include Callbacks` then `include Timestamp` (`base.rb:315-316`), so Timestamp's `_create_record` runs first | matches | none |
| D189.4 | `counter_cache` moves the parent's lock version | `update_counters` bumps the locking column (`counter_cache.rb`) | matches | none |
| D169 | `Query::contains(key)` with limit/offset reads the page, else asks `exists` | `Relation#include?` loads when loaded or limited, else `exists?`-style (`relation.rb`) | matches | none |
| D187.1 | composite key filter renders `a = ? AND b = ?` / `(..) OR (..)` | Arel `CompositePrimaryKey` predicate builder | matches (chosen over row-value `IN` to match Rails) | none |
| D176.0b | `HasManyOf::replace` returns the collection | `replace` returns the target (`collection_association.rb:246-258`) | matches | none |
| D209 | remove callbacks per record; `clear` fires none | `delete_all` fires none (`collection_association.rb`) | matches (the `Err`-aborts point is XD's) | none |
| D173/D193/D213/D214/D221 | default-scope joins, `inverse_of` over `as`/`through`, `soft_delete`, association callbacks (then built), `if:`/`unless:` | `soft_delete` is not Rails (Loco-only, opt-in, not built); the rest are tracked gaps | not built; no Rails contradiction | none |
| D561/D562 | `extract`, `join_lateral` render Rails text on every dialect, SQLite rejects at run time | `Arel::Nodes::Extract`, `Lateral` | matches | none |
| D720 | `extension_enabled?` matches a bare name in any schema | `extensions` returns names without the schema (`postgresql/schema_statements.rb`) | matches | none |
| D142, D157-D161, D268, D138 | process, API shape, crate layout | no Rails behaviour | n/a | none |
| other D1-D799 rows | ports, audits, KPI and corpus work | no behaviour claim | n/a | none |
