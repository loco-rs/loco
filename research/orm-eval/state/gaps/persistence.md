# Gaps, group persistence

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| inheritance | inheritance__test_inherits_custom_primary_key (`model-inheritance`) | a model has what it declares itself; it takes nothing from a parent model (D6343) | none | - |
| persistence | persistence__test_update_attribute_in_before_validation_respects_callback_chain (`save-inside-callback`) | `update_attribute` in a `before_validation` of a new record saves it, and its callbacks run once. The callback has no record to save | none | - |
| persistence | persistence__test_instantiate_creates_a_new_instance (`instantiate-picks-class`) | `Post.instantiate("type" => "SpecialPost")` is a `SpecialPost`. A `Partial` is of the model it is asked for | a `Partial` of an `sti` family that answers its variant | - |
| dirty | dirty__test_partial_insert_off_with_changed_composite_identity_primary_key_attribute, dirty__test_partial_insert_off_with_unchanged_default_function_attribute, dirty__test_partial_insert_off_with_changed_default_function_attribute, dirty__test_virtual_attributes_are_not_written_with_partial_writes_off (`partial-writes-switch`) | `partial_inserts = false` and `partial_updates = false` write every column. A write here names the columns that are set (D163) | a setting of the model or of one write | - |
