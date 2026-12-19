{% set plural_snake = name | plural | snake_case -%}
{% set model = name | singular | pascal_case -%}
to: "tests/models/{{plural_snake}}.rs"
message: "A test for model `{{model}}` was added. Run with `cargo test`."
skip_exists: true
injections:
- into: "tests/models/mod.rs"
  append: true
  skip_if: "mod {{plural_snake}};"
  content: "mod {{plural_snake}};"
---
use loco_rs::prelude::*;
use serial_test::serial;

use {{pkg_name}}::models::{{plural_snake}}::{{model}};

/// The `{{model}}` model matches the table its migration created.
///
/// Counting rows runs a query over the table, which fails if the migration
/// never ran or the model and the schema disagree: a renamed column, a type
/// that does not round-trip. Extend it as the model grows.
#[tokio::test]
#[serial]
async fn can_query_{{plural_snake}}() {
    let boot = crate::support::boot_test()
        .await
        .expect("Failed to boot test application");

    {{model}}::count()
        .on(&boot.app_context.db)
        .await
        .expect("`{{plural_snake}}` should be queryable: the model and its migration must agree");
}
