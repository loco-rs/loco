# Gaps, group persistence

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| dirty | `partial-changes`: dirty__test_attributes_assigned_but_not_selected_are_dirty | a `Partial` takes a value for a column, selected or not, and does not tell what was assigned (`person.changed?` after `Person.select(:id).first`) (D6475) | `Partial::changed()`, true after `set` gave a column it did not hold, or another value | - |
