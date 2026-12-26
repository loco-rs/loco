# nestedattrsx2 — accepts_nested_attributes_for beyond `nested` (D2209)

`nested` (D1859) already covers `limit` (a number, a method, a proc), `reject_if` (`:all_blank`, a proc, a method on the owner), `allow_destroy`
with `_destroy` (also as a form sends it), `update_only` on a `has_one`, `index_errors`, attributes of nested attributes, a nested `belongs_to`
and `dependent`. This app covers what it does not. Captain `Hook` has birds `Polly`, `Kiwi` (`allow_destroy`, `limit: 3`, `:all_blank`,
`index_errors`), toys (`allow_destroy`, a unique name, a proc that rejects "skip"), a `has_one :boat` (`allow_destroy`, replaced when
built without an `id`) and a `has_one :ship` (`update_only`, `allow_destroy`).

| step | covers |
|---|---|
| Y01 | a `has_one` without `update_only`: a new boat replaces the current one (its key is set NULL) |
| Y02 | `allow_destroy` on a `has_one`: `_destroy` removes the boat (and the ship with `update_only`) |
| Y03 | `_destroy` with `reject_if`: a new record flagged `_destroy` is not built, an existing one is destroyed, `:all_blank` ignores the `_destroy` key |
| Y04 | `index_errors` with several invalid records: `birds[0].name` and `birds[2].name` Cov: S.rel.fanout |
| Y05 | `limit` counts the attributes sent (a `_destroy` one too), not the rows stored Cov: S.rel.fanout |
| Y06 | `update_only` with no ship yet creates one |
| Y07 | an owner and its nested records saved in an outer transaction that fails halfway (a unique violation on the second toy): nothing stays Cov: C.tx, C.tx.failed, E.violation.unique |
| Y08 | the same, then the outer transaction fails after the nested save: the owner and the nested rows are rolled back Cov: C.tx, C.tx.failed |
