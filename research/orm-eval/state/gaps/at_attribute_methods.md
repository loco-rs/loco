# Gaps, group at_attribute_methods

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| attributes | `private-column-setter`: attribute_methods__test_bulk_updates_respect_access_control | the column constant of a private field is `pub`, so `Topic::new().set(Topic::title, ..)` and `topic.change().set(Topic::title, ..)` write the field from outside its module, where Rails refuses `new(title: ..)` and `attributes=` for a private writer | give each column constant the visibility of its field | - |
