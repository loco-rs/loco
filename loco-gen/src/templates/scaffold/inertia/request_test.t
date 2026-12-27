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
{% if crud_test %}{% if params == "params" %}use serde_json::json;
{% endif %}
fn payload() -> serde_json::Value {
    let fields: Vec<(&str, serde_json::Value)> = vec![
{%- for f in fields %}{% if not f.owner %}
        ("{{ f.field_name }}", json!({{ f.sample }})),
{%- endif %}{% endfor %}
    ];
    fields.into_iter().collect()
}

/// The JSON of a row made from `payload()`: every key is there, and no other.
fn assert_is_payload(body: &serde_json::Value) {
    let mut expected = payload();
    for key in ["id"{% for f in fields %}{% if f.owner %}, "{{ f.field_name }}"{% endif %}{% endfor %}{% if with_tz %}, "created_at", "updated_at"{% endif %}] {
        assert!(!body[key].is_null(), "no `{key}` in {body}");
        expected[key] = body[key].clone();
    }
    assert_eq!(body, &expected);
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
async fn a_body_it_cannot_read_shows_the_form_again() -> Result<()> {
    let {% if auth %}mut {% endif %}app = boot_test::<App>().await?;
{%- if auth %}
    prepare_data::sign_in_ann(&mut app).await?;
{%- endif %}

    let res = app.request.post("/{{ snake_plural }}").json("not a form").await;

    res.assert_status(StatusCode::FOUND);
    assert_eq!(res.header("location"), "/{{ snake_plural }}/new");
    let form = app.request.get("/{{ snake_plural }}/new").add_cookies(res.cookies()).await;
    assert!(inertia_page(&form)["props"]["errors"]["base"].is_string());
    Ok(())
}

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
    created.assert_status(StatusCode::FOUND);
    let path = created.header("location").to_str().unwrap().to_string();

    let shown = app.request.get(&path).await;
    shown.assert_status_ok();
    let page = inertia_page(&shown);
    assert_eq!(page["component"], "{{ snake_plural }}/Show");
    assert_is_payload(&page["props"]["item"]);
    let edit = app.request.get(&format!("{path}/edit")).await;
    let page = inertia_page(&edit);
    assert_eq!(page["component"], "{{ snake_plural }}/Edit");
    assert_is_payload(&page["props"]["item"]);

    let refused = app.request.put(&path).json("not a form").await;
    refused.assert_status_see_other();
    assert_eq!(refused.header("location"), format!("{path}/edit").as_str());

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
