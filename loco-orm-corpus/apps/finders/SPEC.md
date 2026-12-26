# finders — find, find_by!, sole, first/last(n) (D1914)

`books` (five rows, two titles shared) and an empty `shelves`. Each result is `{"ok": value}` or
`{"error": label, "message": text}`; the message is Rails' `RecordNotFound` / `SoleRecordExceeded` text
(with `?` or `$n` placeholders as the adapter sends them).

| step | covers |
|---|---|
| F01 | `find([ids])`: the order asked for, a repeated id once, `[]`, a missing id (`Couldn't find all Books with 'id': (..) (found n results, but was looking for m).`) Cov: S.in.empty, S.dup.values |
| F02 | `find(id)`: the missing message, on a relation (`Couldn't find Book with 'id'=1 [WHERE ..]`) |
| F03 | `find_by!`, `take!`, `first!`, `last!` on a relation and on an empty table (`Couldn't find Book with [WHERE ..]`, `Couldn't find Shelf`) Cov: S.rows.empty |
| F04 | `sole`, `find_sole_by`: none and many (`Wanted only one Book`) Cov: S.rows.empty, S.rows.single |
| F05 | `first(n)` / `last(n)` with and without an order, a limit, a filter, `n` of 0 and past the end Cov: S.page.boundaries, S.rows.empty |
| F06 | `find` on a relation with `limit`, `offset` and an order |

Not compared: Rails' `find("3")` (a string id) and `find(nil)` (`Couldn't find Book without an ID`): an `Id<Book>`
is typed, so neither compiles. `second!`/`third!` have no Loco form.
