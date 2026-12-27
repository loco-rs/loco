# Decisions, group querying_relation

| No. | Unit | Decision | Text |
|---|---|---|---|
| D4150 | relations (26 Dec) | `#{method} with blank value` is a port and a known gap (`blank-raw-text`), not `compile-fail`: six of the twelve methods take a raw text in loco-orm | [D4150](../decisions/D4150.md) |
| D4151 | serialized attributes (26 Dec) | a time in a serialized column is a port: the field's type (`Json<NaiveDateTime>`) permits it | [D4151](../decisions/D4151.md) |
| D4152 | becomes and errors (26 Dec) | `becomes` of an unsaved record carries its errors, and the copy takes more: a port | [D4152](../decisions/D4152.md) |
| D4153 | zoned minimum and maximum (26 Dec) | `min`/`max` of an `Attr<ZonedAttr>` column are `TimeWithZone` values of the ambient zone | [D4153](../decisions/D4153.md) |
| D4154 | sum with a block (26 Dec) | `relation.sum { .. }` on loaded rows is `Loaded::records` and Rust's `sum`: a port | [D4154](../decisions/D4154.md) |
| D4155 | am serialize_cast_value (26 Dec) | the default `serialize_cast_value` calls `serialize_value`; Rails' returns the value as it is: na(R17), not na(R09) | [D4155](../decisions/D4155.md) |
| D4156 | count of a select (26 Dec) | three rows whose ordinary call gives another number than Rails, with no error, are known gaps (`select-count-rows`, `eager-select-rows`) | [D4156](../decisions/D4156.md) |
| D4157 | filter attributes (26 Dec) | `Debug` of an unsaved record has no column names and no filters: a known gap (`unsaved-debug`), four rows | [D4157](../decisions/D4157.md) |
| D4158 | touch option of update_columns (26 Dec) | `update_columns` on one record has no `touch` option: a known gap (`update-columns-touch`), seven rows | [D4158](../decisions/D4158.md) |
| D6100 | a condition on an included table is text (27 Dec) | a condition or an order on a table a query only includes is written as text, with `references` | [D6100](../decisions/D6100.md) |
| D6101 | methods that change a query in place (27 Dec) | the `!` methods of a relation are the plain ones; the ports say that the object is not the same one | [D6101](../decisions/D6101.md) |
| D6102 | scopes that add loads (27 Dec) | a `#[scope]` takes and answers `Query<Model>`; one that adds a load or a join cannot be followed by another | [D6102](../decisions/D6102.md) |
| D6103 | background reads in a transaction, and pools without them (27 Dec) | `load_async` in a joinable transaction runs at the call; `async_queries(false)` turns the background off | [D6103](../decisions/D6103.md) |
| D6104 | a relation that remembers its first record (27 Dec) | `relation.first` twice is two statements: known gap `query-remembers-first` | [D6104](../decisions/D6104.md) |
| D6105 | select lists of partial records (27 Dec) | `select_partial` keeps the columns a scope narrowed the query to, and reads the key when an include is joined | [D6105](../decisions/D6105.md) |
| D6106 | records and relations as conditions (27 Dec) | a record stands for its key in a typed condition, and a relation has `is_any`, `is_null` and `in_query` | [D6106](../decisions/D6106.md) |
| D6107 | default scopes of a parent class (27 Dec) | a model inherits no default scope; the ports of the inherited ones name each scope on the model | [D6107](../decisions/D6107.md) |
| D6108 | select text that starts with DISTINCT (27 Dec) | `size` of `select("DISTINCT ..")` counts the distinct rows | [D6108](../decisions/D6108.md) |
| D6109 | the query test compares both sides (27 Dec) | where Rails asserts that two live relations are equal, the port runs both and checks each against the recorded value | [D6109](../decisions/D6109.md) |
