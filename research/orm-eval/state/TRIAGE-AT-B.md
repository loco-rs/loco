# TRIAGE-AT-B (D254, attributes): enum_test.toml

File scope changed `out` to `in`; all 100 rows triaged (none untriaged; TOML parses). No row is skip or single-adapter, so no `dialects` field.

## enum_test.toml (100 rows)
| status | count |
|---|---|
| port | 51 |
| compile-fail | 7 |
| na(R04) | 11 |
| na(R09) | 10 |
| na(R10) | 2 |
| na(R11) | 1 |
| na(R17) | 15 (D205: 14 `spec:type-guaranteed:*`, 1 `spec:12.32`) |
| deferred(attribute-default) | 2 |
| deferred(enum-float-values) | 1 |

Rules used: generated predicates/scopes/bang setters are a comparison, filter and `change().x(..).update` (port); dirty rows port as in dirty_test (changeset); string/symbol/number coercion of enum input is R04; `respond_to?` and Ruby method override/freeze/Struct keys are R09; no generated enum methods (reserved names, `scopes: false`, clash warnings) is R17 type-guaranteed:no-generated-enum-methods; `validate:` rows R17 type-guaranteed:enum-closed-variants.

## Unsure rows
- enum__test_type_cast, enum__test_type_serialize: variant/int mapping is portable (`as_int`/`from_int`) but the rows assert pass-through of unknown values; chose R04.
- enum__test_find_via_where_with_values.to_s, _with_large_number, _should_be_type_casted: string/oversized numeric cast; R04 (could be R17 spec:12.2).
- enum__test_find_via_where_with_symbols/strings: ported; the `:prohibited` no-match assertion has no typed form and is dropped.
- enum__test_validate_inclusion_of_value_in_array: ported, but basics guide says `#[db_enum]` columns need no `inclusion`; check the list typed over an enum works.
- enum__test_uses_default_value_from_database_on_initialization (and custom mapping): Rails reads the DB default on an unsaved `new`; ported as insert-then-read of `#[column(default)]`.
- enum__test_deserialize_nil_value_to_enum_which_defines_nil_value_to_hash, _assign_nil_value_to_enum_which_defines_nil_value_to_hash: Rails names NULL `forgotten`; ported as `Option` None.
- enum__test_invalid_definition_values_raise_an_ArgumentError and the five `:_x is invalid in the new API` rows: compile-fail by macro rejection; probes need plausibility check (could be R16/R17).
- enum__test_data_type_of_Enum_type, _supports_attributes_declared_with_a_explicit_type: R10 (`type_for_attribute`); could port via `db.schema()`.
- enum__test_attribute_for_database vs _attributes_for_database: first port (`as_int`), second R11 (attribute hash).

## mappings.toml entries needed (assert_raises classes)
ArgumentError, RuntimeError, NoMethodError
