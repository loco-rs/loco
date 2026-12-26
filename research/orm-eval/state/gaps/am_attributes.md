# Gaps of the `am_attributes` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| attributes | `private-field-constant`: am__attribute_methods__test_should_not_interfere_with_respond_to_if_the_attribute_has_a_private_protected_method | the constant of a private field is private, so another module cannot set it; `AttributeMethods` still answers for the field when it is asked by name | left: a model does not say at run time which fields are private, and a `pub(crate)` field, which an app reads this way, would need a rule of its own | 12.7 |
| attributes | `private-field-constant`: am__attribute_methods__test_should_not_interfere_with_respond_to_if_the_attribute_has_a_private_protected_method (L331, L338): `AttributeMethods::responds_to(name)` is true for a private field, where Rails' `respond_to?` is false without `include_all`. The constant itself now has the visibility of its field | a list of the private fields in the model, and `responds_to_all(name)` for the other form | 12.7 |
| attributes | `missing-attribute-name`: no row | reading a runtime attribute that was not loaded answers `Error::UnknownAttribute`; Rails raises `MissingAttributeError`. `Error::MissingAttribute` holds `&'static str` names only | owned names in `Error::MissingAttribute` | n/a |
