to: src/controllers/{{ snake_plural }}.rs
skip_exists: true
message: "Controller `{{ pascal_singular }}` was added successfully.{% if auth %} Its pages require a sign-in — re-run with `--no-auth` to generate public ones.{% endif %}"
injections:
- into: src/controllers/mod.rs
  append: true
  content: "pub mod {{ snake_plural }};"
- into: src/routes.rs
  at: routes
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

/// What the form sends{% if has_owner %}: the owner is never in it{% endif %}.
#[derive(Deserialize, Validate)]
pub struct {{ pascal_singular }}Params {
{% for f in fields %}{% if not f.owner %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endif %}{% endfor %}}

pub async fn index(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    inertia: Inertia,
    Query(pagination): Query<PaginationQuery>,
) -> Result<Response> {
    let page = {{ list_query }}
        .order({{ pascal_singular }}::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;
    let page = page.map(|{{ item }}| {{ pascal_singular }}View::new(&{{ item }}));
    inertia.render("{{ snake_plural }}/Index", data!({ "{{ snake_plural }}": Pager::from(page) }))
}

pub async fn show(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    inertia: Inertia,
    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
{% if has_owner %}    let {{ item }} = {{ item }}.owned_by(&user)?;
{% endif %}    inertia.render("{{ snake_plural }}/Show", data!({ "item": {{ pascal_singular }}View::new(&{{ item }}) }))
}

pub async fn new(inertia: Inertia) -> Result<Response> {
    inertia.render("{{ snake_plural }}/New", data!({}))
}

/// Shows the new row, or the form again with what the model refused.
pub async fn create(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    inertia: Inertia,
    session: Session,
    form: Result<Valid<Json<{{ pascal_singular }}Params>>, Invalid>,
) -> Result<Response> {
    let {{ params }} = match form {
        Ok(Valid(Json(params))) => params,
        Err(invalid) => {
            let session = invalid.flash_errors(session)?;
            return inertia.session(session)?.redirect(&path(new, ())?);
        }
    };
    let created = {{ pascal_singular }}::new()
        {%- for f in fields %}
        .set({{ pascal_singular }}::{{ f.field_name }}, {{ f.set_expr }})
        {%- endfor %}
        .create()
        .await;
    let (session, to) = match created {
        Ok({{ item }}) => (
            session.flash("notice", "{{ human_singular_title }} was created.")?,
            path(show, &{{ item }})?,
        ),
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?, path(new, ())?),
        Err(err) => return Err(err.into()),
    };
    inertia.session(session)?.redirect(&to)
}

pub async fn edit(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    inertia: Inertia,
    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
{% if has_owner %}    let {{ item }} = {{ item }}.owned_by(&user)?;
{% endif %}    inertia.render("{{ snake_plural }}/Edit", data!({ "item": {{ pascal_singular }}View::new(&{{ item }}) }))
}

/// Shows the row, or the form again with what the model refused.
pub async fn update(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    inertia: Inertia,
    session: Session,
    Record({{ item }}): Record<{{ pascal_singular }}>,
    form: Result<Valid<Json<{{ pascal_singular }}Params>>, Invalid>,
) -> Result<Response> {
{% if has_owner %}    let {{ item }} = {{ item }}.owned_by(&user)?;
{% endif %}    let id = {{ item }}.id;
    let {{ params }} = match form {
        Ok(Valid(Json(params))) => params,
        Err(invalid) => {
            let session = invalid.flash_errors(session)?;
            return inertia.session(session)?.redirect(&path(edit, id)?);
        }
    };
    let updated = {{ item }}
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
            session.flash("notice", "{{ human_singular_title }} was updated.")?,
            path(show, id)?,
        ),
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?, path(edit, id)?),
        Err(err) => return Err(err.into()),
    };
    inertia.session(session)?.redirect(&to)
}

pub async fn destroy(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    inertia: Inertia,
    session: Session,
    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
    {{ item }}{% if has_owner %}.owned_by(&user)?{% endif %}.destroy().await?;
    let session = session.flash("notice", "{{ human_singular_title }} was deleted.")?;
    inertia.session(session)?.redirect(&path(index, ())?)
}
