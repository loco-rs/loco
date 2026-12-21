to: src/controllers/{{ snake_plural }}.rs
skip_exists: true
message: "Controller `{{ pascal_singular }}` was added successfully.{% if auth %} Its routes require {% if extractor %}a JWT{% else %}a signed-in user{% endif %} — re-run with `--no-auth` to generate public routes.{% endif %}"
injections:
- into: src/controllers/mod.rs
  append: true
  content: "pub mod {{ snake_plural }};"
- into: src/app.rs
  after: "AppRoutes::"
  content: "            {% if open %}.allow_unauthenticated(|routes| routes.add_route(controllers::{{ snake_plural }}::routes())){% else %}.add_route(controllers::{{ snake_plural }}::routes()){% endif %}"
---
#![allow(clippy::unused_async)]
use axum::http::StatusCode;
use loco_rs::prelude::*;

use crate::{
    dtos::{
{%- if dtos_before_common %}
        {{ snake_plural }}::{Create{{ pascal_singular }}, {{ pascal_singular }}Dto, Update{{ pascal_singular }}},
        common::Page,
{%- else %}
        common::Page,
        {{ snake_plural }}::{Create{{ pascal_singular }}, {{ pascal_singular }}Dto, Update{{ pascal_singular }}},
{%- endif %}
    },
{%- if has_owner and model_after_users %}
    models::{{ user_module }}::User,
{%- endif %}
    models::{{ snake_plural }}::{% if enums %}{self, {{ pascal_singular }}}{% else %}{{ pascal_singular }}{% endif %},
{%- if has_owner and not model_after_users %}
    models::{{ user_module }}::User,
{%- endif %}
};

#[debug_handler]
async fn list(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    State(ctx): State<AppContext>,
    Query(pagination): Query<PaginationQuery>,
) -> Result<Json<Page<{{ pascal_singular }}Dto>>> {
    let page = {{ pascal_singular }}::query()
{%- for f in fields %}{% if f.owner %}
        .filter({{ pascal_singular }}::{{ f.field_name }}.eq({{ owner_id }}))
{%- endif %}{% endfor %}
        .order({{ pascal_singular }}::id)
        .paginate(pagination.page, pagination.page_size)
        .on(&ctx.db)
        .await?;

    Ok(Json(Page::from_orm(page)))
}

#[debug_handler]
async fn get_one(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    State(ctx): State<AppContext>,
    Path(id): Path<Id<{{ pascal_singular }}>>,
) -> Result<Response> {
    let item = {{ pascal_singular }}::find(id).on(&ctx.db).await?;
{% for f in fields %}{% if f.owner %}    // Someone else's row looks the same as a missing one.
    if item.{{ f.field_name }} != {{ owner_id }} {
        return not_found();
    }
{% endif %}{% endfor %}    Ok(Json({{ pascal_singular }}Dto::from(item)).into_response())
}

#[debug_handler]
async fn create(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    State(ctx): State<AppContext>,
    Json(params): Json<Create{{ pascal_singular }}>,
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
    .on(&ctx.db)
    .await?;

    Ok((StatusCode::CREATED, Json({{ pascal_singular }}Dto::from(item))).into_response())
}

#[debug_handler]
async fn update(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    State(ctx): State<AppContext>,
    Path(id): Path<Id<{{ pascal_singular }}>>,
    Json(params): Json<Update{{ pascal_singular }}>,
) -> Result<Response> {
    let item = {{ pascal_singular }}::find(id).on(&ctx.db).await?;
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
        .on(&ctx.db)
        .await?;

    Ok(Json({{ pascal_singular }}Dto::from(item)).into_response())
}

#[debug_handler]
async fn remove(
{% if has_owner %}    {{ owner_param }},
{% elif extractor %}    _auth: auth::JWT,
{% endif %}    State(ctx): State<AppContext>,
    Path(id): Path<Id<{{ pascal_singular }}>>,
) -> Result<Response> {
    let item = {{ pascal_singular }}::find(id).on(&ctx.db).await?;
{% for f in fields %}{% if f.owner %}    if item.{{ f.field_name }} != {{ owner_id }} {
        return Err(Error::CustomError(
            StatusCode::FORBIDDEN,
            loco_rs::controller::ErrorDetail::with_reason("forbidden"),
        ));
    }
{% endif %}{% endfor %}    item.destroy().on(&ctx.db).await?;

    Ok(StatusCode::NO_CONTENT.into_response())
}

pub fn routes() -> Routes {
    Routes::new()
        .prefix("/api/{{ snake_plural }}")
        .get("/", list)
        .post("/", create)
        .get("/{id}", get_one)
        .put("/{id}", update)
        .patch("/{id}", update)
        .delete("/{id}", remove)
}
