to: "tests/mailers/{{module_name}}.rs"
skip_exists: true
message: "Tests for `{{struct_name}}` added in `tests/mailers/{{module_name}}.rs`. Run `cargo test`."
injections:
- into: "tests/mailers/mod.rs"
  append: true
  content: "mod {{ module_name }};"
---
use {{pkg_name}}::{app::App, mailers::{{module_name}}::{{struct_name}}};

use loco_rs::testing::prelude::*;
{%- for action in actions %}

#[tokio::test]
async fn {{action.name}}() -> Result<()> {
    let app = boot_test::<App>().await?;
    let mail = {{struct_name}}::{{action.name}}("to@example.org").render(&app.app_context)?;

    assert_eq!(mail.subject, "{{action.subject}}");
    assert_eq!(mail.to, ["to@example.org"]);
    for body in [mail.html, mail.text] {
        assert!(body.is_some_and(|body| body.contains("Hi")));
    }
    Ok(())
}
{%- endfor %}
