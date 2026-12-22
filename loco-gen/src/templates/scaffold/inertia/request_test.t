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
async fn the_pages_render() -> Result<()> {
    let {% if auth %}mut {% endif %}app = boot_test::<App>().await?;
{%- if auth %}
    prepare_data::sign_in_ann(&mut app).await?;
{%- endif %}

    for (path, component) in [
        ("/{{ snake_plural }}", "{{ snake_plural }}/Index"),
        ("/{{ snake_plural }}/new", "{{ snake_plural }}/New"),
    ] {
        let res = app.request.get(path).await;
        res.assert_status_ok();
        assert_eq!(inertia_page(&res)["component"], component);
    }
    Ok(())
}
{% if auth %}
#[tokio::test]
async fn requires_a_sign_in() -> Result<()> {
    let app = boot_test::<App>().await?;

    let res = app
        .request
        .get("/{{ snake_plural }}")
        .add_header("accept", "text/html")
        .await;

    res.assert_status_see_other();
    let to = res.header("location").to_str().unwrap().to_string();
    assert!(to.starts_with("/session/new"), "{to}");
    Ok(())
}
{% endif %}
#[tokio::test]
async fn missing_row_is_not_found() -> Result<()> {
    let {% if auth %}mut {% endif %}app = boot_test::<App>().await?;
{%- if auth %}
    prepare_data::sign_in_ann(&mut app).await?;
{%- endif %}

    let res = app.request.get("/{{ snake_plural }}/999999").await;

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

    let created = app.request.post("/{{ snake_plural }}").json(&payload()).await;
    created.assert_status(axum::http::StatusCode::FOUND);
    let path = created.header("location").to_str().unwrap().to_string();

    let shown = app.request.get(&path).await;
    shown.assert_status_ok();
    assert_eq!(inertia_page(&shown)["component"], "{{ snake_plural }}/Show");
    let edit = app.request.get(&format!("{path}/edit")).await;
    assert_eq!(inertia_page(&edit)["component"], "{{ snake_plural }}/Edit");

    let updated = app.request.put(&path).json(&payload()).await;
    updated.assert_status_see_other();
    assert_eq!(updated.header("location"), path.as_str());
    let removed = app.request.delete(&path).await;
    removed.assert_status_see_other();
    assert_eq!(removed.header("location"), "/{{ snake_plural }}");
    let gone = app.request.get(&path).await;
    gone.assert_status_not_found();
    Ok(())
}
{% endif %}
