# Gaps of the `associations_autosave` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| autosave | autosave_association__test_should_automatically_save_bang_the_associated_model_if_it_sets_the_inverse_record (`save-through-inverse`) | `ship.pirate = pirate; pirate.save!` saves the ship. That needs one object shared by both ends (D110) | none | - |
