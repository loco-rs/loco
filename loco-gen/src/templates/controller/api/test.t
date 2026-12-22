{% set file_name = name |  snake_case -%}
{% set module_name = file_name | pascal_case -%}
to: tests/requests/{{ file_name }}.rs
skip_exists: true
message: "Tests for controller `{{module_name}}` was added successfully. Run `cargo test`."
injections:
- into: tests/requests/mod.rs
  append: true
  content: "pub mod {{ file_name }};"
---
use {{pkg_name}}::app::App;

use loco_rs::testing::prelude::*;

#[tokio::test]
async fn can_get_{{ name | plural | snake_case }}() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.get("/api/{{ name | plural | snake_case }}").await;
{% if closed and not extractor %}    // every route needs a signed-in user unless `src/routes.rs` draws it in
    // `routes.allow_unauthenticated(..)`
    res.assert_status_unauthorized();
{% elif auth %}    // this route takes an `auth::JWT` extractor, so an anonymous request is
    // rejected. To exercise the handler itself, sign a user in first -- see
    // https://loco.rs/docs/how-to/jwt-auth
    res.assert_status_unauthorized();
{% else %}    res.assert_status_ok();

    // you can assert content like this:
    // assert_eq!(res.text(), "content");
{% endif %}    Ok(())
}
{% for action in actions %}
#[tokio::test]
async fn can_call_{{action.name}}() -> Result<()> {
    let app = boot_test::<App>().await?;
    let res = app.request.{{action.verb}}("/api/{{ name | plural | snake_case }}{{action.test_path}}").await;
    res.{% if closed %}assert_status_unauthorized{% else %}assert_status_ok{% endif %}();
    Ok(())
}
{% endfor -%}
