to: tests/requests/{{ file }}.rs
skip_exists: true
{% if actions -%}
message: "Tests for controller `{{ module_name }}` were added successfully. Run `cargo test`."
{% endif -%}
injections:
- into: tests/requests/{{ folder }}
  append: true
  content: "pub mod {{ file_name }};"
---
{% if actions -%}
{% if sign_in %}use {{ up }}prepare_data;
{% endif %}use {{ pkg_name }}::app::App;

use loco_rs::testing::prelude::*;
{%- for action in actions %}

#[tokio::test]
async fn can_{{ action.verb }}_{{ action.name }}() -> Result<()> {
    let {% if sign_in %}mut {% endif %}app = boot_test::<App>().await?;
{%- if closed %}
    let res = app.request.{{ action.verb }}("{{ action.test_path }}").await;
    // Every route needs a signed-in user, unless `src/routes.rs` draws it in
    // `routes.allow_unauthenticated(..)`.
    res.assert_status_unauthorized();
{%- endif %}
{%- if sign_in %}

    prepare_data::sign_in_ann(&mut app).await?;
{%- endif %}
{%- if sign_in or not closed %}
    let res = app.request.{{ action.verb }}("{{ action.test_path }}").await;
    res.assert_status_ok();
{%- if action.page and inertia %}
    assert_eq!(inertia_page(&res)["component"], "{{ action.page }}");
{%- elif action.page %}
    assert!(res.text().contains("{{ action.controller }}#{{ action.name }}"));
{%- endif %}
{%- endif %}
    Ok(())
}
{%- endfor %}
{% else -%}
//! No action to test yet.
{% endif -%}
