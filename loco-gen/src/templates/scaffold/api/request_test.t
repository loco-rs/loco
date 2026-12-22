to: tests/requests/{{ snake_plural }}.rs
skip_exists: true
message: "Request test for `{{ snake_plural }}` was added successfully."
injections:
- into: tests/requests/mod.rs
  append: true
  content: "mod {{ snake_plural }};"
---
{% if auth %}use super::prepare_data;
{% endif %}use {{ pkg_name }}::app::App;
use loco_rs::testing::prelude::*;
{% if crud_test %}
fn payload() -> serde_json::Value {
    serde_json::json!({
{%- for f in fields %}{% if not f.owner %}
        "{{ f.field_name }}": {{ f.sample }},
{%- endif %}{% endfor %}
    })
}
{% endif %}
#[tokio::test]
async fn list_responds_ok() -> Result<()> {
    let {% if auth %}mut {% endif %}app = boot_test::<App>().await?;
{%- if auth %}
    prepare_data::sign_in_ann(&mut app).await?;
{%- endif %}

    let res = app.request.get("/api/{{ snake_plural }}").await;

    res.assert_status_ok();
    Ok(())
}
{% if auth %}
#[tokio::test]
async fn requires_a_token() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app.request.get("/api/{{ snake_plural }}").await;

    res.assert_status_unauthorized();
    Ok(())
}
{% endif %}
#[tokio::test]
async fn missing_row_is_not_found() -> Result<()> {
    let {% if auth %}mut {% endif %}app = boot_test::<App>().await?;
{%- if auth %}
    prepare_data::sign_in_ann(&mut app).await?;
{%- endif %}

    let res = app.request.get("/api/{{ snake_plural }}/999999").await;

    res.assert_status_not_found();
    Ok(())
}
{% if crud_test %}
#[tokio::test]
async fn create_show_update_and_remove() -> Result<()> {
    let {% if auth %}mut {% endif %}app = boot_test::<App>().await?;
{%- if auth %}
    prepare_data::sign_in_ann(&mut app).await?;
{%- endif %}

    let created = app.request.post("/api/{{ snake_plural }}").json(&payload()).await;
    created.assert_status(axum::http::StatusCode::CREATED);
    let id = created.json::<serde_json::Value>()["id"].clone();
    let path = format!("/api/{{ snake_plural }}/{id}");

    let shown = app.request.get(&path).await;
    shown.assert_status_ok();
    let updated = app.request.put(&path).json(&payload()).await;
    updated.assert_status_ok();
    let removed = app.request.delete(&path).await;
    removed.assert_status(axum::http::StatusCode::NO_CONTENT);
    let gone = app.request.get(&path).await;
    gone.assert_status_not_found();
    Ok(())
}
{% endif %}