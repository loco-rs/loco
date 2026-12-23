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
//! The pages of `{{ pascal_singular }}`, in `assets/views/{{ snake_plural }}/`.

use loco_rs::prelude::*;
use serde::{Deserialize, Serialize};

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
#[derive(Clone, Deserialize, Serialize)]
pub struct {{ pascal_singular }}Params {
{% for f in fields %}{% if not f.owner %}{% if f.form_attr %}    {{ f.form_attr }}
{% endif %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endif %}{% endfor %}}

pub async fn index(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    ViewEngine(v): ViewEngine<TeraView>,
    Query(pagination): Query<PaginationQuery>,
) -> Result<Response> {
    let page = {{ list_query }}
        .order({{ pascal_singular }}::id)
        .paginate(pagination.page, pagination.page_size)
        .await?;
    let page = page.map(|{{ item }}| {{ pascal_singular }}View::new(&{{ item }}));
    format::view(&v, "{{ snake_plural }}/index.html", data!({ "page": Pager::from(page) }))
}

pub async fn show(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    ViewEngine(v): ViewEngine<TeraView>,
    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
{% if has_owner %}    let {{ item }} = {{ item }}.owned_by(&user)?;
{% endif %}    format::view(&v, "{{ snake_plural }}/show.html", data!({ "item": {{ pascal_singular }}View::new(&{{ item }}) }))
}

pub async fn new(ViewEngine(v): ViewEngine<TeraView>) -> Result<Response> {
    format::view(&v, "{{ snake_plural }}/new.html", data!({}))
}

/// Shows the new row, or the form again with what the model refused.
pub async fn create(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    session: Session,
    Form(params): Form<{{ pascal_singular }}Params>,
) -> Result<Response> {
    let input = params.clone();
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
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?.flash_input(&input)?, path(new, ())?),
        Err(err) => return Err(err.into()),
    };
    format::render().session(session)?.redirect(&to)
}

pub async fn edit(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    ViewEngine(v): ViewEngine<TeraView>,
    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
{% if has_owner %}    let {{ item }} = {{ item }}.owned_by(&user)?;
{% endif %}    format::view(&v, "{{ snake_plural }}/edit.html", data!({ "item": {{ pascal_singular }}View::new(&{{ item }}) }))
}

/// Shows the row, or the form again with what the model refused.
pub async fn update(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    session: Session,
    Record({{ item }}): Record<{{ pascal_singular }}>,
    Form(params): Form<{{ pascal_singular }}Params>,
) -> Result<Response> {
    let input = params.clone();
    let id = {{ item }}.id;
    let updated = {{ item }}{% if has_owner %}
        .owned_by(&user)?{% endif %}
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
        Err(orm::Error::Validation(errors)) => (session.flash_errors(&errors.into())?.flash_input(&input)?, path(edit, id)?),
        Err(err) => return Err(err.into()),
    };
    format::render().session(session)?.redirect(&to)
}

pub async fn destroy(
{% if has_owner %}    CurrentUser(user): CurrentUser<User>,
{% endif %}    session: Session,
    Record({{ item }}): Record<{{ pascal_singular }}>,
) -> Result<Response> {
    {{ item }}{% if has_owner %}.owned_by(&user)?{% endif %}.destroy().await?;
    let session = session.flash("notice", "{{ human_singular_title }} was deleted.")?;
    format::render().session(session)?.redirect(&path(index, ())?)
}
