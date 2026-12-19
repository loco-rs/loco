to: tests/requests/{{ snake_plural }}.rs
skip_exists: true
message: "Request test for `{{ snake_plural }}` was added successfully."
injections:
- into: tests/requests/mod.rs
  append: true
  content: "mod {{ snake_plural }};"
---
{% if auth %}use super::prepare_data;
{% endif %}use serial_test::serial;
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
#[serial]
async fn list_responds_ok() {
    crate::support::request(|request, ctx| async move {
{%- if auth %}
        let user = prepare_data::init_user_login(&request, &ctx).await;
        let (key, value) = prepare_data::auth_header(&user.token);
        let path = "/api/{{ snake_plural }}";
        let response = request.get(path).add_header(key, value).await;
{%- else %}
        let _ = &ctx;
        let path = "/api/{{ snake_plural }}";
        let response = request.get(path).await;
{%- endif %}
        assert_eq!(response.status_code(), 200);
    })
    .await;
}
{% if auth %}
#[tokio::test]
#[serial]
async fn requires_a_token() {
    crate::support::request(|request, _ctx| async move {
        let response = request.get("/api/{{ snake_plural }}").await;
        assert_eq!(response.status_code(), 401);
    })
    .await;
}
{% endif %}
#[tokio::test]
#[serial]
async fn missing_row_is_not_found() {
    crate::support::request(|request, ctx| async move {
{%- if auth %}
        let user = prepare_data::init_user_login(&request, &ctx).await;
        let (key, value) = prepare_data::auth_header(&user.token);
        let path = "/api/{{ snake_plural }}/999999";
        let response = request.get(path).add_header(key, value).await;
{%- else %}
        let _ = &ctx;
        let path = "/api/{{ snake_plural }}/999999";
        let response = request.get(path).await;
{%- endif %}
        assert_eq!(response.status_code(), 404);
    })
    .await;
}
{% if crud_test %}
#[tokio::test]
#[serial]
async fn create_show_update_and_remove() {
    crate::support::request(|request, ctx| async move {
{%- if auth %}
        let user = prepare_data::init_user_login(&request, &ctx).await;
        let (key, value) = prepare_data::auth_header(&user.token);
{%- else %}
        let _ = &ctx;
{%- endif %}

        let created = request
            .post("/api/{{ snake_plural }}")
{%- if auth %}
            .add_header(key.clone(), value.clone())
{%- endif %}
            .json(&payload())
            .await;
        assert_eq!(created.status_code(), 201);
        let id = created.json::<serde_json::Value>()["id"].clone();
        let path = format!("/api/{{ snake_plural }}/{id}");

        let shown = request
            .get(&path)
{%- if auth %}
            .add_header(key.clone(), value.clone())
{%- endif %}
            .await;
        assert_eq!(shown.status_code(), 200);

        let updated = request
            .put(&path)
{%- if auth %}
            .add_header(key.clone(), value.clone())
{%- endif %}
            .json(&payload())
            .await;
        assert_eq!(updated.status_code(), 200);

        let removed = request
            .delete(&path)
{%- if auth %}
            .add_header(key.clone(), value.clone())
{%- endif %}
            .await;
        assert_eq!(removed.status_code(), 204);

        let gone = request.get(&path){% if auth %}.add_header(key, value){% endif %}.await;
        assert_eq!(gone.status_code(), 404);
    })
    .await;
}
{% endif %}