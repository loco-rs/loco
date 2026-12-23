# Gaps of the `am_attributes` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| attributes | `private-field-constant`: am__attribute_assignment__test_assign_private_attribute, am__attribute_methods__test_should_not_interfere_with_respond_to_if_the_attribute_has_a_private_protected_method | the column constant of a private field is `pub`, so `Model::new().set(Model::metadata, ..)` and `AttributeMethods` reach an attribute that Rails refuses to assign or read from outside. The compile-fail rows show the private field itself. Not changed: Rails still allows a condition on a private attribute, and a private constant would take that away | a setter bound that needs the field to be visible, separate from the constant used in conditions | 12.7 |
| attributes | `missing-attribute-name`: no row | reading a runtime attribute that was not loaded answers `Error::UnknownAttribute`; Rails raises `MissingAttributeError`. `Error::MissingAttribute` holds `&'static str` names only | owned names in `Error::MissingAttribute` | n/a |
