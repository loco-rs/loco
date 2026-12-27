{% set file_name = name |  snake_case -%}
{% set module_name = file_name | pascal_case -%}
to: tests/tasks/{{ file_name }}.rs
skip_exists: true
message: "Tests for task `{{module_name}}` was added successfully. Run `cargo test`."
injections:
- into: tests/tasks/mod.rs
  append: true
  content: "pub mod {{ file_name }};"
---
use {{pkg_name}}::app::App;

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn test_can_run_{{name | snake_case}}() -> Result<()> {
    let app = boot_test::<App>().await?;

    app.run_task("{{name}}", &[]).await?;
    Ok(())
}
