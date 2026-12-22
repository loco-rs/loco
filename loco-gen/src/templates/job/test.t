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
use {{pkg_name}}::app::App;
use {{pkg_name}}::jobs::{{module_name}}::{{struct_name}};
use {{pkg_name}}::jobs::{{module_name}}::{{struct_name}}Args;

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn test_{{module_name}}() -> Result<()> {
    let app = boot_test::<App>().await?;

    let args = Json({{struct_name}}Args {});
    let queued = {{struct_name}}::perform_later(&app.ctx, &args);
    app.scope(queued).await?;
    // Nothing is left to run when the test config runs jobs inline.
    app.perform_enqueued_jobs().await?;

    app.assert_performed_jobs(1);
    Ok(())
}
