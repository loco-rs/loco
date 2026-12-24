{% set file_name = name |  snake_case -%}
{% set module_name = file_name | pascal_case -%}
to: "src/tasks/{{file_name}}.rs"
skip_exists: true
message: "A Task `{{module_name}}` was added successfully. Run with `cargo loco task {{name}}`."
injections:
- into: "src/tasks/mod.rs"
  append: true
  content: "pub mod {{ file_name }};"
- into: src/app.rs
  at: tasks
  skip_if: "tasks::{{file_name}}::{{module_name}}\\)"
  content: "        tasks.register(crate::tasks::{{file_name}}::{{module_name}});"
---
use loco_rs::{cli::output::say_args, prelude::*};

pub struct {{module_name}};
impl Task for {{module_name}} {
    fn task(&self) -> TaskInfo {
        TaskInfo {
            name: "{{name}}".to_string(),
            detail: "Task generator".to_string(),
        }
    }
    // Write it as `async fn run(..) -> Result<()>` once the body awaits something.
    fn run(
        &self,
        _app_context: &AppContext,
        _vars: &task::Vars,
    ) -> impl std::future::Future<Output = Result<()>> + Send {
        // `cargo loco task {{name}} key:value file.txt --flag`
        //   vars.cli_arg("key")  -> the `key:value` pairs
        //   vars.args()          -> every argument, verbatim (`&[String]`)
        say_args(format_args!("Task {{module_name}} generated"));
        std::future::ready(Ok(()))
    }
}
