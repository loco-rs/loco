# dirtyx2 (D2802)

Dirty tracking, second pass (the first is `dirty`, D1865), on one table `notes` (`title` nullable string, `body`, `score`, `ratio`, `price` decimal(8,2), `meta` and `list` JSON, `done` nullable boolean, `due` date).
No timestamps (the first pass covers the stamps). Each step reads the same record Rails reads; steps run in order on one database.

| step | covers |
|---|---|
| D01 | `has_changes_to_save?`, `changed_attribute_names_to_save`, `changed`, `changes_to_save`, `changes`; assigning the held value |
| D02 | `attributes_in_database`, `attribute_in_database`, `_was`, `will_save_change_to_x?` |
| D03 | `will_save_change_to_x?(from:, to:)`, `x_changed?(from:, to:)` |
| D04 | `restore_attributes` (a list, all), `restore_x!` |
| D05 | `clear_attribute_changes([:title])`: the value stays, the write goes; the save |
| D06 | a string changed "in place" and built back Cov: S.str.empty_ws |
| D07 | JSON: a key added, key order, array order, nil and `{}` Cov: S.json.structure, S.json.null |
| D08 | a JSON array: push, pop back, equal, reordered Cov: S.json.structure |
| D09 | `saved_changes`, `saved_change_to_x`, `x_before_last_save` after a save; the same on a reloaded record |
| D10 | `saved_change_to_x?(from:, to:)`, `x_previously_changed?`, `x_previously_was` |
| D11 | integer, float, decimal: equal values and close values Cov: S.dec.precision, S.float.special |
| D12 | `""` against nil, both ways Cov: S.str.empty_ws, S.null.heavy |
| D13 | booleans and nil Cov: S.bool.repr, S.null.heavy |
| D14 | dates and nil Cov: S.time.range, S.null.heavy |
| D15 | a new record: its changes, and what the save reports (the id) |
| D16 | a save with nothing to save clears the saved changes; assigning held values |
| D17 | `clear_changes_information`: values stay, nothing is written |
| D18 | `attribute_will_change!`: a change with the same value, written |

Intentional differences: text spellings (`"3"`, `"off"`, `"2026-01-15"`) are not assigned to typed columns; casting is `typecast` / `attrtypes`. Rails' in-place mutation of a string, hash or array is a new value on a changeset.
`price` needs `#[column(decimal(8, 2))]` to round on assignment as Rails does from the database scale (D2503).
