# Gaps of the `associations_eager` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | strict_loading__test_strict_loading_has_one_reload, strict_loading__test_strict_loading_with_has_many_singular_association_and_reload | `reload-forgets-preloads`: `reload` of a strict record preloads again what the record had loaded (Rails `strict_loaded_associations`). A record keeps the loaded values, not the loads that made them (D6253) | `reload` that keeps the load set of the query | |
| eager loading | associations__eager__test_attribute_alias_in_where_references_association_name (`include-joins-under-association-name`) | a condition on an included association joins it under the association's name. The port asks for the join with `eager_load_as` (D6251) | `includes_as`, joined when the query refers to the name | - |
