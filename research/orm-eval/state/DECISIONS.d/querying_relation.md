# Decisions, group querying_relation

| No. | Unit | Decision | Text |
|---|---|---|---|
| D4150 | relations (26 Dec) | `#{method} with blank value` is a port and a known gap (`blank-raw-text`), not `compile-fail`: six of the twelve methods take a raw text in loco-orm | [D4150](../decisions/D4150.md) |
| D4151 | serialized attributes (26 Dec) | a time in a serialized column is a port: the field's type (`Json<NaiveDateTime>`) permits it | [D4151](../decisions/D4151.md) |
