{% set module_name = name | snake_case -%}
{% set struct_name = module_name | pascal_case -%}
to: "src/jobs/{{module_name}}.rs"
skip_exists: true
message: "A job `{{struct_name}}` was added successfully. Queue it with `{{struct_name}}::perform_later(&ctx, &args).await?`.{% if needs_worker_process %} Run it with `cargo loco start --worker`.{% endif %}"
injections:
- into: "src/jobs/mod.rs"
  append: true
  content: "pub mod {{ module_name }};"
- into: "src/app.rs"
  at: jobs
  skip_if: "register::<([a-z_:]*::)?{{struct_name}}>"
  content: "jobs.register::<crate::jobs::{{module_name}}::{{struct_name}}>();"
---
use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

pub struct {{struct_name}};

/// What `{{struct_name}}::perform_later` queues, as JSON. A model can be the
/// argument instead (`type Args = Post;`): it is queued as its id and loaded
/// again before `perform` runs.
#[derive(FilteredDebug, Deserialize, Serialize)]
pub struct {{struct_name}}Args {}

impl Job for {{struct_name}} {
    type Args = Json<{{struct_name}}Args>;

    // Drop the `allow` once `perform` awaits something.
    #[allow(unknown_lints, clippy::unused_async_trait_impl)]
    async fn perform(_ctx: &AppContext, Json(_args): Json<{{struct_name}}Args>) -> Result<()> {
        // TODO: the work goes here.
        Ok(())
    }
}
