# Gaps of the `at_enum` tests

| area | row id | missing capability | suggested API | SPEC |
|---|---|---|---|---|
| enums | `enum-boolean`: enum__test_assign_false_value_to_a_field_defined_as_boolean, enum__test_find_via_where_should_be_type_casted | an enum over a boolean column (`enum :boolean_status, { enabled: true, disabled: false }`): `#[db_enum]` takes `int`, `text` and `float`, so the column is a plain `bool` with no labels, scopes or predicates | `#[db_enum(bool, on(Book::boolean_status))]` with `#[stored(true)]` / `#[stored(false)]` | n/a |
| enums | `new-database-default`: enum__test_uses_default_value_from_database_on_initialization, enum__test_uses_default_value_from_database_on_initialization_when_using_custom_mapping | `Book.new` holds the column defaults before it is saved; an unsaved record of a `#[column(default)]` field answers `None` until the created row is read | fill the unsaved record from the schema dump, or a `Model::new_with_defaults().on(&db)` | 3 |
