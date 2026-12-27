# jsonx2 — as_json options: key order, column types, nested include options, root (D2701, queue 158)

The `json` app covers only/except/methods/include one level at a time. This one adds what an application leans on
next: the key order of `as_json` (Rails lists `attribute_names`, the column order of the table), every column
type's JSON form, `include` nested with its own only/except/methods at each level (belongs_to, has_one,
has_many), `include_root_in_json` with a nested include, and the edge cases of `only`/`except`. Fixed NOW 2026-03-01 12:00Z.
Steps print the `to_json` text parsed, plus `keys` (the top-level key order) where order is the point.

| step | covers |
|---|---|
| X01 | key order: a model whose struct declares its fields in another order than the table's columns |
| X02 | every column type: bigint, float, decimal, date, timestamp, boolean, NULL of each Cov: S.null.heavy, S.dec.precision, S.time.precision |
| X03 | `only` in a different order than the columns, a name that is not a column, `except` of the key, `only` + `except` |
| X04 | nested include, three levels, an `only`, an `except` and a `methods` at each level |
| X05 | `has_one` include, present and absent Cov: S.null.heavy |
| X06 | `root`: a record, a record with a nested include (the include has no root), a list |
| X07 | `methods` and `only`: the computed key stays, in the order methods then includes |
