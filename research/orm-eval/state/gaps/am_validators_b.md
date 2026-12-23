# Gaps found while porting `am_validators_b`

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| validations | `validate-without-context`: am__validations__validations_context__test_with_a_class_that_adds_errors_on_create_and_validating_a_new_model_with_no_arguments, am__validations__callbacks__test_on_condition_is_respected_for_validation_without_context | `validate()` runs with the context `create` or `update`, as ActiveRecord's `valid?`; ActiveModel's has none (D3920) | none planned | D3920 |
