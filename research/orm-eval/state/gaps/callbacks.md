# Gaps, group callbacks

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| callbacks | callbacks__test_inheritance_of_callbacks (`model-inheritance`) | a model has what it declares itself; it takes nothing from a parent model (D6343) | none | - |
| nested attributes | nested_attributes_with_callbacks__test_assignment_updates_records_in_target_when_loaded_and_callback_loads_target (`nested-attributes-loaded-target`) | a callback run by a nested assignment loads the association of the owner in hand, and the assignment then writes to the rows it loaded. A callback here has no owner in hand | none | - |
