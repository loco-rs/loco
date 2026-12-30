# Gaps, group at_attribute_methods

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| attributes | attribute_methods__test_alias_attribute_method_on_a_sti_class_is_available_on_subclasses, attribute_methods__test_alias_attribute_method_on_an_abstract_class_is_available_on_subclasses, attributes__test_attributes_added_after_subclasses_load_are_inherited, attributes__test_children_inherit_custom_properties | `model-inheritance`: a model has the attributes, aliases and enum bindings it declares itself; a Rails subclass has its parent's (D6343) | `#[model(inherits = Parent)]`; an attribute macro sees only the struct it is on, so the parent's fields would have to come from a macro the parent generates | - |
| attributes | attribute_methods__test_write_attribute | `write-attribute-by-string`: `topic["title"] = ..`. A record has no writer that takes a name as text | - | - |
| attributes | attribute_methods__test_attribute_method_returns_false_if_the_table_does_not_exist | `attribute-names-of-missing-table`: `attribute_method?` is false when the table is missing. A model names its attributes itself | none | - |
