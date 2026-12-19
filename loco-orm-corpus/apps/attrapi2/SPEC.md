# attrapi2 (D1936)

The change-tracking API beyond `dirty` (D1865): `attribute_will_change!` forces a write, `clear_attribute_changes`,
`changes_applied`, `saved_changes` after create vs update vs a forced no-op write, and `restore_attributes` of
a forced change. Table `docs` (title, body, qty), no timestamps. Each step reports the UPDATE/INSERT column
lists. Rails wins.

| Step | Does | Out |
|---|---|---|
| Y01 | `title_will_change!` then save: the column is written with the same value | columns, changes |
| Y02 | `clear_attribute_changes([:title])` after assigning: nothing is written | columns, changed? |
| Y03 | saved_changes after create, after update, after a forced write | maps |
| Y04 | `restore_attributes` of a changed and a forced column | values, changed? |
| Y05 | changes after a save are empty; a second save sends no statement Cov: S.rows.single | counts |
