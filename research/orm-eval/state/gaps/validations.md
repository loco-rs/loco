# Gaps of the `validations` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| validations | validations__numericality_validation__test_aliased_attribute (`decimal-text-not-a-number`) | `numericality` on a decimal column refuses the text "abcd" in Rails, which looks at the value before its cast. `DecimalInput::from("abcd")` is cast to 0 as it is set, so the rule sees a number and the record is valid | keep the text of a `DecimalInput` that is no number for the rule, as a float is marked today | - |
