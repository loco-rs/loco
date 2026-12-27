# Gaps of the `am_attributes` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| attributes | `private-field-constant`: am__attribute_methods__test_should_not_interfere_with_respond_to_if_the_attribute_has_a_private_protected_method (L331, L338): `AttributeMethods::responds_to(name)` is true for a private field, where Rails' `respond_to?` is false without `include_all`. The constant itself now has the visibility of its field | a list of the private fields in the model, and `responds_to_all(name)` for the other form | 12.7 |
| attributes | `missing-attribute-name`: no row | reading a runtime attribute that was not loaded answers `Error::UnknownAttribute`; Rails raises `MissingAttributeError`. `Error::MissingAttribute` holds `&'static str` names only | owned names in `Error::MissingAttribute` | n/a |
