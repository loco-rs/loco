to: src/controllers/{{ snake_plural }}.rs
skip_exists: true
message: "Controller `{{ pascal_singular }}` was added successfully.{% if auth %} Its routes require a JWT — re-run with `--no-auth` to generate public routes.{% endif %}"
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
#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::prelude::*;

use crate::{
{%- if has_owner and model_after_users %}
    models::{{ user_module }}::User,
{%- endif %}
    models::{{ snake_plural }}::{% if enums %}{self, {{ pascal_singular }}}{% else %}{{ pascal_singular }}{% endif %},
{%- if has_owner and not model_after_users %}
    models::{{ user_module }}::User,
{%- endif %}
{%- if enums %}
    views::{
{%- if views_before_common %}
        {{ snake_plural }}::{ {%- for e in enums %}{{ e.enum_type }}, {% endfor %}{{ pascal_singular }}View},
        common::Page,
{%- else %}
        common::Page,
        {{ snake_plural }}::{ {%- for e in enums %}{{ e.enum_type }}, {% endfor %}{{ pascal_singular }}View},
{%- endif %}
    },
{%- elif views_before_common %}
    views::{ {{- snake_plural }}::{{ pascal_singular }}View, common::Page},
{%- else %}
    views::{common::Page, {{ snake_plural }}::{{ pascal_singular }}View},
{%- endif %}
};

/// What a client may send: the owner key is never in it.
#[derive(serde::Deserialize)]
pub struct Params {
{% for f in fields %}{% if not f.owner %}    {{ f.field_name }}: {{ f.rust_type }},
{% endif %}{% endfor %}}

#[debug_handler{% if has_owner or extractor %}(state = AppContext){% endif %}]
pub async fn index(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    Query(pagination): Query<PaginationQuery>,
) -> Result<Json<Page<{{ pascal_singular }}View>>> {
    let page = {{ pascal_singular }}::query()
{%- for f in fields %}{% if f.owner %}
        .filter({{ pascal_singular }}::{{ f.field_name }}.eq({{ owner_id }}))
{%- endif %}{% endfor %}
        .order({{ pascal_singular }}::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;

    Ok(Json(Page::from_orm(page)))
}

#[debug_handler{% if has_owner or extractor %}(state = AppContext){% endif %}]
pub async fn show(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    Path(id): Path<Id<{{ pascal_singular }}>>,
) -> Result<Response> {
    let item = {{ pascal_singular }}::find(id).await?;
{% for f in fields %}{% if f.owner %}    // Someone else's row looks the same as a missing one.
    if item.{{ f.field_name }} != {{ owner_id }} {
        return not_found();
    }
{% endif %}{% endfor %}    Ok(Json({{ pascal_singular }}View::new(&item)).into_response())
}

#[debug_handler{% if has_owner or extractor %}(state = AppContext){% endif %}]
pub async fn create(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    Json(params): Json<Params>,
) -> Result<Response> {
    let item = {{ pascal_singular }}::create(
        {{ pascal_singular }}::new()
        {%- for f in fields %}
        {%- if f.owner %}
            .set({{ pascal_singular }}::{{ f.field_name }}, {{ owner_id }})
        {%- else %}
            .set({{ pascal_singular }}::{{ f.field_name }}, {{ f.set_expr }})
        {%- endif %}
        {%- endfor %},
    )
    .await?;

    Ok((StatusCode::CREATED, Json({{ pascal_singular }}View::new(&item))).into_response())
}

#[debug_handler{% if has_owner or extractor %}(state = AppContext){% endif %}]
pub async fn update(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    Path(id): Path<Id<{{ pascal_singular }}>>,
    Json(params): Json<Params>,
) -> Result<Response> {
    let item = {{ pascal_singular }}::find(id).await?;
{% for f in fields %}{% if f.owner %}    if item.{{ f.field_name }} != {{ owner_id }} {
        return Err(Error::CustomError(
            StatusCode::FORBIDDEN,
            loco_rs::controller::ErrorDetail::with_reason("forbidden"),
        ));
    }
{% endif %}{% endfor %}    let item = item
        .change()
        {%- for f in fields %}
        {%- if not f.owner %}
        .set({{ pascal_singular }}::{{ f.field_name }}, {{ f.set_expr }})
        {%- endif %}
        {%- endfor %}
        .update()
        .await?;

    Ok(Json({{ pascal_singular }}View::new(&item)).into_response())
}

#[debug_handler{% if has_owner or extractor %}(state = AppContext){% endif %}]
pub async fn destroy(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    Path(id): Path<Id<{{ pascal_singular }}>>,
) -> Result<Response> {
    let item = {{ pascal_singular }}::find(id).await?;
{% for f in fields %}{% if f.owner %}    if item.{{ f.field_name }} != {{ owner_id }} {
        return Err(Error::CustomError(
            StatusCode::FORBIDDEN,
            loco_rs::controller::ErrorDetail::with_reason("forbidden"),
        ));
    }
{% endif %}{% endfor %}    item.destroy().await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}
