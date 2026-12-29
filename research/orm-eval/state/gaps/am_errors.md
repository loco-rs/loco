# Gaps, group am_errors

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| activemodel | am__railtie__test_secure_password_min_cost_is_true_in_the_test_environment, am__railtie__test_secure_password_min_cost_is_false_in_the_development_environment | the rows boot a Rails app, so they are `na(R14)`; but nothing lowers the bcrypt cost for a whole test process, only `secure_password(cost = 4)` per column | a process setting, set by loco-rs in the test environment | - |
| activemodel | am__error__test_initialize, am__nested_error__test_initialize, am__nested_error__test_initialize_with_overriding_attribute_and_type (`error-holds-no-record`), am__errors__test_errors_are_marshalable | an error does not hold its record (`error.base`): D3860, D4878 | none | - |
