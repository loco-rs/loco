# Ported rows with a decision or no port, group 9

`ported_rows_9.tsv` has one line for each of the 623 rows: id, verdict, manifest status, note. "weaker" and "reachable" are
the state before the edit; the edits are in the tests. Notes of `ok`
rows that list lines name the recorded assertions of the Rails test.

Verdicts: ok 409, weaker 185, missing 15, reachable 11, reason 3.

An opaque or volatile recorded value makes `check` skip the assertion without failing. The skips of a run
(`--show-output`, lines `oracle: SKIP`) name them: none is left in these rows.

## Missing behaviour

| area | gap: rows | what is missing | what would fix it | SPEC |
|---|---|---|---|---|
| misc | `role-by-request-verb`: database_selector__test_the_middleware_chooses_writing_role_with_post_request, database_selector__test_the_middleware_chooses_reading_role_with_get_request | nothing in loco-orm or loco-rs picks the role from the verb of a request (GET and HEAD read, the others write): `DatabaseSelector::scope(now, reads)` takes the answer from the caller; `known_gap` on both databases | a layer in loco-rs that calls `DatabaseSelector::scope(now, method.is_safe())`, with a hook to decide otherwise | - |
| adapters | `sqlite-query-after-failed-reconnect`: adapter__test_disconnect_and_recover_on_configure_connection_failure, adapter__test_disconnect_and_recover_on_configure_connection_timeout | on SQLite a statement on a `Connection` whose `reconnect()` failed (or was cancelled) panics with `a leased slot is connected`; Rails connects again and runs it. PostgreSQL does. `known_gap` on SQLite | `Connection::revive` opens the SQLite slot again when it holds no connection, instead of returning at once | - |
| misc | `unsaved-inspect-override`: core__test_pretty_print_overridden_by_inspect | `Unsaved::inspect`, `full_inspect` and `pretty_print` do not ask the model's `Inspect` override: a new record prints the default text, a stored one the override; no error | the three methods in `write/unsaved.rs` ask `inspect_override` and `inspect_attribute` as `Model::inspect` does | - |
| misc | `quoted-time-of-an-instant`: quoting__test_quoted_time_dst_local | `quoted_time` takes an instant in Rails and puts it on 2000-01-01 before it asks the zone; here only a time of day can be quoted, so an app that turns a July instant into a local time of day gets the summer offset | a `quoted_time(instant, zone)` in `raw::quoting` | - |
| misc | `reset-named-sequence`: fixtures__test_resets_to_min_pk_with_specified_pk_and_sequence | `reset_pk_sequence!(table, primary_key, sequence_name)`: `SchemaOps::reset_pk_sequence` takes the table and finds the key and its sequence; a sequence the column does not own cannot be named | optional key and sequence arguments on `reset_pk_sequence` | - |
| fixtures | `null-in-a-fixture-set`: fixtures__test_bulk_insert_with_a_multi_statement_query_raises_an_exception_when_any_insert_fails | `insert_fixtures_set` binds a JSON null as a NULL of type text, so on PostgreSQL two rows with a NULL in an integer column fail with `42804` (`column is of type integer but expression is of type text`), and a NULL in a `NOT NULL` column is not a `NotNullViolation` | type the NULL from the table's column, as the YAML path does | - |
| adapters | `document-default-of-a-new-record`: adapters__postgresql__hstore__test_default, adapters__postgresql__json__test_default, adapters__postgresql__json__test_default_before_type_cast, adapters__sqlite3__json__test_default, adapters__sqlite3__json__test_default_before_type_cast | `Model::new().new_record(&db)` reads the default of a `jsonb`, `json` or `hstore` column as NULL, with no error; Rails gives the default. The row an insert writes is right. `known_gap` on both databases | `parse` in `write/unsaved.rs` reads the remaining literal types (documents, dates, times, uuid, arrays) | - |
| associations | `scoped-habtm-clear`: habtm `test_associations_with_conditions` | `clear()` and `replace(..)` through a `has_and_belongs_to_many` with a `scope` delete the join rows of every target, also of those the scope leaves out; the same `clear()` through a scoped `has_many .. through` does too. Rails deletes the join rows of the targets the relation reads. No error | the delete of join rows joined to (or limited to the keys of) the scoped targets | - |
| associations | `graph-set-ids-same-join-table`: habtm `test_habtm_saving_multiple_relationships` | two `Graph::set_ids` on two relations of one owner over the same join table: the second replaces the first's rows, so two of the four developers are linked. Rails adds both lists to a new record. No error | `set_ids` on a new owner inserts and deletes nothing | - |
| persistence | `partial-inserts-setting`: habtm `test_has_and_belongs_to_many_while_partial_inserts_false` | `partial_inserts = false` (an insert that names every column) has no setting; an insert names the columns it was given | a model or connection setting that writes every column | - |
| validations | `uniqueness-of-a-kind-sees-siblings`: validations__uniqueness_validation__test_validate_uniqueness_scoped_to_defining_class | the query of a `uniqueness` rule on an STI kind has no condition on the kind: a row of a sibling or parent kind (a plain `Reply`) counts as "taken" for a `UniqueReply`, on both databases. Rails looks among the kind that declares the rule and its descendants (`type IN ('UniqueReply', 'SillyUniqueReply')`), so it accepts the record | `unique_taken` in `write.rs` adds the kinds of the model that declares the rule to its query | - |

Without a row that fails for them: `HabtmOf` and `ThroughManyOf` have no `proxy_association`;
`Fixtures::get_composite` reads integer keys only; a scoped has_many through `replace(..)` is by reading the code only.
