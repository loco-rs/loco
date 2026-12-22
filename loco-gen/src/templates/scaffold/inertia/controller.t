to: src/controllers/{{ snake_plural }}.rs
skip_exists: true
message: "Controller `{{ pascal_singular }}` was added successfully.{% if auth %} Its pages require a sign-in — re-run with `--no-auth` to generate public ones.{% endif %}"
injections:
- into: src/controllers/mod.rs
  append: true
  content: "pub mod {{ snake_plural }};"
- into: src/routes.rs
  after: "fn draw\\("
  content: |2-
{%- if open %}
        routes.allow_unauthenticated(|routes| {
            routes.resources(resources!(controllers::{{ snake_plural }}));
        });
{%- else %}
        routes.resources(resources!(controllers::{{ snake_plural }}));
{%- endif %}
---
//! The pages of `{{ pascal_singular }}`, in `frontend/src/pages/{{ snake_plural }}/`.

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

/// What the form sends{% if has_owner %}: the owner key is never in it{% endif %}.
#[derive(serde::Deserialize)]
pub struct Params {
{% for f in fields %}{% if not f.owner %}    {{ f.field_name }}: {{ f.rust_type }},
{% endif %}{% endfor %}}

#[debug_handler(state = AppContext)]
pub async fn index(
{% if has_owner %}    {{ owner_param }},
{% endif %}    inertia: Inertia,
    Query(pagination): Query<PaginationQuery>,
) -> Result<Response> {
    let page = {{ pascal_singular }}::query()
{%- for f in fields %}{% if f.owner %}
        .filter({{ pascal_singular }}::{{ f.field_name }}.eq({{ owner_id }}))
{%- endif %}{% endfor %}
        .order({{ pascal_singular }}::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;

    let {{ snake_plural }}: Page<{{ pascal_singular }}View> = Page::from_orm(page);
    inertia.render("{{ snake_plural }}/Index", data!({ "{{ snake_plural }}": {{ snake_plural }} }))
}

#[debug_handler(state = AppContext)]
pub async fn show(
{% if has_owner %}    {{ owner_param }},
{% endif %}    inertia: Inertia,
    Path(id): Path<Id<{{ pascal_singular }}>>,
) -> Result<Response> {
    let item = {% if has_owner %}find(&user, id){% else %}{{ pascal_singular }}::find(id){% endif %}.await?;
    inertia.render("{{ snake_plural }}/Show", data!({ "item": {{ pascal_singular }}View::new(&item) }))
}

#[debug_handler(state = AppContext)]
pub async fn new(inertia: Inertia) -> Result<Response> {
    inertia.render("{{ snake_plural }}/New", data!({}))
}

/// Shows the new row, or the form again with what the model refused.
#[debug_handler(state = AppContext)]
pub async fn create(
{% if has_owner %}    {{ owner_param }},
{% endif %}    inertia: Inertia,
    session: Session,
    Json(params): Json<Params>,
) -> Result<Response> {
    let created = {{ pascal_singular }}::create(
        {{ pascal_singular }}::new()
        {%- for f in fields %}
        {%- if f.owner %}
            .set({{ pascal_singular }}::{{ f.field_name }}, {{ owner_id }})
        {%- else %}
            .set({{ pascal_singular }}::{{ f.field_name }}, {{ f.set_expr }})
        {%- endif %}
        {%- endfor %},
    )
    .await;

    let (session, to) = match created {
        Ok(item) => (
            session.flash("notice", "{{ pascal_singular }} was created.")?,
            path(show, item.id)?,
        ),
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?, path(new, ())?),
        Err(err) => return Err(err.into()),
    };
    Ok((session, inertia.redirect(&to)?).into_response())
}

#[debug_handler(state = AppContext)]
pub async fn edit(
{% if has_owner %}    {{ owner_param }},
{% endif %}    inertia: Inertia,
    Path(id): Path<Id<{{ pascal_singular }}>>,
) -> Result<Response> {
    let item = {% if has_owner %}find(&user, id){% else %}{{ pascal_singular }}::find(id){% endif %}.await?;
    inertia.render("{{ snake_plural }}/Edit", data!({ "item": {{ pascal_singular }}View::new(&item) }))
}

/// Shows the row, or the form again with what the model refused.
#[debug_handler(state = AppContext)]
pub async fn update(
{% if has_owner %}    {{ owner_param }},
{% endif %}    inertia: Inertia,
    session: Session,
    Path(id): Path<Id<{{ pascal_singular }}>>,
    Json(params): Json<Params>,
) -> Result<Response> {
    let item = {% if has_owner %}find(&user, id){% else %}{{ pascal_singular }}::find(id){% endif %}.await?;
    let updated = item
        .change()
        {%- for f in fields %}
        {%- if not f.owner %}
        .set({{ pascal_singular }}::{{ f.field_name }}, {{ f.set_expr }})
        {%- endif %}
        {%- endfor %}
        .update()
        .await;

    let (session, to) = match updated {
        Ok(_) => (
            session.flash("notice", "{{ pascal_singular }} was updated.")?,
            path(show, id)?,
        ),
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?, path(edit, id)?),
        Err(err) => return Err(err.into()),
    };
    Ok((session, inertia.redirect(&to)?).into_response())
}

#[debug_handler(state = AppContext)]
pub async fn destroy(
{% if has_owner %}    {{ owner_param }},
{% endif %}    inertia: Inertia,
    session: Session,
    Path(id): Path<Id<{{ pascal_singular }}>>,
) -> Result<Response> {
    let item = {% if has_owner %}find(&user, id){% else %}{{ pascal_singular }}::find(id){% endif %}.await?;
    item.destroy().await?;

    let session = session.flash("notice", "{{ pascal_singular }} was deleted.")?;
    Ok((session, inertia.redirect(&path(index, ())?)?).into_response())
}
{% if has_owner %}
/// The row with this id. Someone else's looks the same as a missing one.
async fn find(user: &User, id: Id<{{ pascal_singular }}>) -> Result<{{ pascal_singular }}> {
    let item = {{ pascal_singular }}::find(id).await?;
{% for f in fields %}{% if f.owner %}    if item.{{ f.field_name }} != user.id {
        return Err(Error::NotFound);
    }
{% endif %}{% endfor %}    Ok(item)
}
{% endif %}
