{% set module_name = name | snake_case -%}
{% set struct_name = module_name | pascal_case -%}
to: "tests/jobs/{{module_name}}.rs"
skip_exists: true
message: "Test for job `{{struct_name}}` was added successfully. Run `cargo test`."
injections:
- into: tests/jobs/mod.rs
  append: true
  content: "pub mod {{ module_name }};"
- into: tests/mod.rs
  append: true
  skip_if: "mod jobs;"
  content: "mod jobs;"
---
use loco_rs::testing::prelude::*;
use loco_rs::prelude::{Job, Json};
use {{pkg_name}}::app::App;
use {{pkg_name}}::jobs::{{module_name}}::{{struct_name}};
use {{pkg_name}}::jobs::{{module_name}}::{{struct_name}}Args;
use serial_test::serial;

#[tokio::test]
#[serial]
async fn test_{{module_name}}() {
    let boot = boot_test::<App>().await.unwrap();

    // The test config runs jobs inline (`ForegroundBlocking`), so this
    // returns once the job has run.
    {{struct_name}}::perform_later(&boot.app_context, &Json({{struct_name}}Args {}))
        .await
        .unwrap();
}
