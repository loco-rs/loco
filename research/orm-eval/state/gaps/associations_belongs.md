# Gaps of the `associations_belongs` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| belongs_to | associations__belongs_to_associations__test_resetting_the_association (`reset-keeps-value`) | after `account.assoc(..).reset()` the reader `account.firm()` still answers the firm that was loaded; Rails reads it again | `reset` clears what the record holds | - |
| belongs_to | associations__belongs_to_associations__test_should_set_foreign_key_on_create_association_with_unpersisted_owner (`create-association-on-unsaved`) | `tagging.create_tag` on an unsaved tagging. An unsaved row has no association to create through (D6432) | `create_<name>` on an unsaved row | - |
| belongs_to | associations__belongs_to_associations__test_should_set_foreign_key_on_save, associations__belongs_to_associations__test_should_set_foreign_key_on_save_2 (`key-reaches-record-in-hand`) | saving the new firm of a client puts its key on the client in hand. A row is a value that saving another row does not change (D6432) | none | - |
| belongs_to | associations__belongs_to_associations__test_polymorphic_stale_state_handles_nil_foreign_keys_correctly (`polymorphic-type-override`) | `create!(record: blob, record_type: "Document")`: the type name is set apart from the record. The variant decides it here (D6432) | none | - |
