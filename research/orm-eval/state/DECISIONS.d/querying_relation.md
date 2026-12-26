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
