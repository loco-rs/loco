# TRIAGE-AT-F (D254): forbidden_attributes_protection_test, filter_attributes_test

Both files moved to scope "in". Oracle: every row passes on sqlite and postgres (no skips), so no `dialects`.

## forbidden_attributes_protection_test (16)
- port: 9 (permitted/regular-hash construction, create_with and where with permitted or plain values, where.not permitted, both strong-params-style nested association rows via Graph::nested + save)
- na(R17) D205 `spec:12.7`: 6 (forbidden raise for mass assignment, STI column, create_with, where, where.not; blank assign_attributes). Loco has no `Post.new(hash)` / `assign_attributes`, so a "forbidden" params object cannot be constructed.
- deferred(sti): 1 (permitted `type: "Client"` instantiates the subclass)

## filter_attributes_test (12)
- deferred(filter-attributes): 11 (inspect / attribute_for_inspect / pretty_print redaction by name, partial string, regex, proc, per-model override, nil not filtered, "[FILTERED]" literal value). No Debug redaction exists in SPEC or src.
- na(R09) D254: 1 (proc filter does not break Marshal dump)

## Unsure rows
- forbidden_attributes_protection__test_blank_attributes_should_not_raise: R17 12.7 chosen; could be port (an empty changeset is a no-op).
- forbidden_attributes_protection__test_strong_params_style_objects_work_with_singular_associations and ..._collection_associations: port assumes Graph::nested then save and read back; the in-memory unsaved read (`part.ship.name` on `ShipPart.new`) is SPEC 12.7, so these could be R17/deferred(nested-attributes).
- filter_attributes__test_filter_attributes_on_pretty_print*: PP is Ruby protocol; judged by behaviour (redaction) as deferred, R09 is arguable.
- forbidden_attributes_protection__test_where_works_with_permitted_params: assumes where(..).create! (scope_for_create) is expressible.
