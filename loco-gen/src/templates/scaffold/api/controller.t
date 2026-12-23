to: src/controllers/{{ snake_plural }}.rs
skip_exists: true
message: "Controller `{{ pascal_singular }}` was added successfully.{% if auth %} Its routes require a signed-in user — re-run with `--no-auth` to generate public routes.{% endif %}"
injections:
- into: src/controllers/mod.rs
  append: true
  content: "pub mod {{ snake_plural }};"
- into: src/routes.rs
  after: "fn draw\\("
  content: |2-
{%- if open %}
        routes.allow_unauthenticated(|routes| {
            routes.namespace("api", |api| {
                api.resources(resources!(controllers::{{ snake_plural }}, except: [new, edit]));
            });
        });
{%- else %}
        routes.namespace("api", |api| {
            api.resources(resources!(controllers::{{ snake_plural }}, except: [new, edit]));
        });
{%- endif %}
---
use axum::http::{header, StatusCode};
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::{
{%- if has_owner %}
    models::{
{%- if model_after_users %}{{ user_module }}::User, {% endif %}{{ model_module }}::{% if enums %}{self, {{ pascal_singular }}}{% else %}{{ pascal_singular }}{% endif %}{% if not model_after_users %}, {{ user_module }}::User{% endif %}},
{%- else %}
    models::{{ model_module }}::{% if enums %}{self, {{ pascal_singular }}}{% else %}{{ pascal_singular }}{% endif %},
{%- endif %}
    views::{{ snake_plural }}::{% if enums %}{ {%- for e in enums %}{{ e.enum_type }}, {% endfor %}{{ pascal_singular }}View}{% else %}{{ pascal_singular }}View{% endif %},
};

/// What a client may send{% if has_owner %}: the owner is never in it{% endif %}.
#[derive(Deserialize)]
pub struct {{ pascal_singular }}Params {
{% for f in fields %}{% if not f.owner %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endif %}{% endfor %}}

pub async fn index(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    Query(pagination): Query<PaginationQuery>,
) -> Result<Response> {
    let page = {{ list_query }}
        .order({{ pascal_singular }}::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;
    format::json(Pager::from(page.map(|{{ item }}| {{ pascal_singular }}View::new(&{{ item }}))))
}

pub async fn show(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
{% if has_owner %}    let {{ item }} = {{ item }}.owned_by(&user)?;
{% endif %}    format::json({{ pascal_singular }}View::new(&{{ item }}))
}

pub async fn create(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    Json(params): Json<{{ pascal_singular }}Params>,
) -> Result<Response> {
    let {{ item }} = {{ pascal_singular }}::new()
        {%- for f in fields %}
        .set({{ pascal_singular }}::{{ f.field_name }}, {{ f.set_expr }})
        {%- endfor %}
        .create()
        .await?;
    let location = path(show, &{{ item }})?;
    format::render()
        .status(StatusCode::CREATED)
        .header(header::LOCATION, location)
        .json({{ pascal_singular }}View::new(&{{ item }}))
}

pub async fn update(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    Record({{ item }}): Record<{{ pascal_singular }}>,
    Json(params): Json<{{ pascal_singular }}Params>,
) -> Result<Response> {
    let {{ item }} = {{ item }}{% if has_owner %}
        .owned_by(&user)?{% endif %}
        .change()
        {%- for f in fields %}
        {%- if not f.owner %}
        .set({{ pascal_singular }}::{{ f.field_name }}, {{ f.set_expr }})
        {%- endif %}
        {%- endfor %}
        .update()
        .await?;
    format::json({{ pascal_singular }}View::new(&{{ item }}))
}

pub async fn destroy(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
    {{ item }}{% if has_owner %}.owned_by(&user)?{% endif %}.destroy().await?;
    format::render().status(StatusCode::NO_CONTENT).empty()
}
