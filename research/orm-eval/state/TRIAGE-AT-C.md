# TRIAGE-AT-C (D254): serialized_attribute_test, store_test, json_attribute_test

All three files moved to scope "in"; every row has status and decision (D254, or D205 for R17). Oracle: one Rails skip
(`SerializedAttributeTestWithYamlSafeLoad#test_serialized_time_attribute`, both adapters, tag `oracle:skip`); no single-adapter rows, so no `dialects`.
Basis: `Json<T>` is the serialize/store column (SPEC §9.4, §12 "serialize, store, store_accessor": shipped); a store accessor is a struct field, prefix/suffix is field naming; column dirty tracking is the changeset (D123). Per-key dirty is not built.

## serialized_attribute_test (63)
- port 45
- compile-fail 1 (assigning a String where `Json<HashMap>` is declared)
- na(R09) 4 (dup, Class object serialized x2, frozen coder payload)
- na(R10) 1 (declaring `serialize` runs no query: no runtime reflection)
- na(R11) 8 (symbolize_names coder option; type registry decoration x2; custom coder/type mutation detection; concurrent runtime redeclaration; YAML permitted_classes; serialized-representation compare; the Rails-skipped safe-load Time row)
- na(R15) 1 (YAML in an integer column: SQLite affinity quirk)
- na(R17) 1 (D205 `spec:type-guaranteed:no-arg-constructor`)
- deferred(custom-coder) 1, deferred(serialized-default-null) 1

## store_test (52)
- port 28
- deferred(store-accessor-dirty) 12 (`color_changed?`, `_was`, `_change`, `saved_change_to_<accessor>`, `_before_last_save`)
- na(R10) 4 (`stored_attributes` reflection x4), na(R09) 1 (YAML dump/load of a record)
- na(R11) 6 (HashWithIndifferentAccess / symbol-vs-string key behaviour x5, store-vs-accessor mass-assignment precedence)
- na(R17) 1 (D205 `spec:type-guaranteed:store-column-type`)

## json_attribute_test (1)
- na(R14) 1 (invalid JSON swallowed and sent to `Rails.error`; Loco returns `Error::Decode`)

## Unsure rows
- serialized_attribute__test_values_cast_from_nil_are_persisted_as_nil: Rails stores `{}` for a Hash-typed serialize as NULL, so `where(content: nil)` finds both rows. Loco stores `{}` as `'{}'`. Could be na(R17) if the divergence is accepted.
- serialized_attribute__test_serialize_with_coder: custom dump/load coder; no custom column codec in SPEC (Json<T> is serde only). Could be port with a serde-implementing struct.
- serialized_attribute__test_serialize_attribute_can_be_serialized_in_an_integer_column: na(R15) is a guess (typed column vs field mismatch; check_schema would reject).
- serialized_attribute__test_json_read_legacy_null: port assumes `Option<Json<Option<T>>>` or a Value document reads JSON null as absent; SPEC §9.4 reads `Some(Json(Null))` distinctly.
- serialized_attribute (YamlSafeLoad) test_changed_in_place_compare_serialized_representation (R11) and ..._comparable_is_set (port): depends on whether the changeset compares typed values or serialized text; key order is not preserved on PostgreSQL jsonb.
- serialized_attribute__test_serialize_attribute_via_select_method_when_time_zone_available (both classes): port; the MissingAttributeError half is a typed projection having no such field.
- serialized_attribute__test_serialized_attribute_should_raise_exception_on_assignment_with_wrong_type: compile-fail needs a trybuild probe.
- serialized_attribute__test_classes_without_no_arg_constructors_are_not_supported: R17 type-guaranteed is a stretch (could be R09/R10).
- store__test_writing_store_attributes_does_not_update_unchanged_value: port assumes an `Option` field with skip-if-none; a dynamic key absent-vs-nil is not representable in a typed struct.
- store__test_updating_the_store_won't_mark_accessor_as_changed_if_the_whole_store_was_updated, ..._and_changing_it_back_...: also assert `settings_changed?`; judged by the accessor half (deferred).
- store__test_store_takes_precedence_when_updating_store_and_accessor: na(R11) is a guess (mass-assignment order).
- store__test_all_stored_attributes_are_returned and the three siblings: R10 vs a derive-time field list.
- store accessor overrides (`phone_number`, `color` with super): port as a plain method on the struct.
