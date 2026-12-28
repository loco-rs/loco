# Gaps, group associations_nested

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | nested_attributes__test_if_association_is_not_loaded_and_child_doesn_t_change_and_i_am_saving_a_grandchild_then_in_memory_record_should_be_used (L1121) | `nested-target-second-level`: the records nested in a nested entry cannot be read through the owner's graph before the save. The port reads the grandchild through a graph of the part (L1121) | `Attached::targets(relation)` | - |
