# Findersx2 corpus app (D2006)
Table `items(id, name unique, grp, qty)`, six rows. Steps F01..F14 follow CONVENTIONS. Error steps compare the text of Rails' `RecordNotFound` with `Error::NotFound`'s.

| step | covers |
|---|---|
| F01, F02 | `find_by!` (hit, miss with its message: `take_or_fail`); `find_by` with several conditions |
| F03..F06 | `find([ids])` in the order asked, with duplicates; the message of a missing id and of a list with missing ids ("found 1 results, but was looking for 2"); an empty list |
| F07, F08 | `find_or_initialize_by` and `find_or_create_by` with a block |
| F09 | `create_or_find_by` on the unique `name`: the existing row comes back, not created Cov: E.race.unique |
| F10 | `first!`, `last!`, `take!` (`first_or_fail`, `last_or_fail`, `take_or_fail`) and their miss messages Cov: S.rows.empty |
| F11..F13 | `second` .. `fifth`, `forty_two`, `second_to_last`, `third_to_last` (`nth`, `nth_last`) over the table and over a narrowed ordered relation; `first(n)` / `last(n)` |
| F14 | `find` on a relation that does not hold the row |
