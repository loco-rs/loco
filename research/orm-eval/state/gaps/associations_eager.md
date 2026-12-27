# Gaps of the `associations_eager` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| associations | strict_loading__test_strict_loading_has_one_reload, strict_loading__test_strict_loading_with_has_many_singular_association_and_reload | `reload-forgets-preloads`: `reload` of a strict record preloads again what the record had loaded (Rails `strict_loaded_associations`). A record keeps the loaded values, not the loads that made them (D6253) | `reload` that keeps the load set of the query | |
