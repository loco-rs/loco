{% set file_name = name |  snake_case -%}
{% set module_name = file_name | pascal_case -%}
to: src/controllers/{{ file_name }}.rs
skip_exists: true
message: "Controller `{{module_name}}` was added successfully.{% if closed %} Its routes require {% if extractor %}a JWT{% else %}a signed-in user{% endif %}.{% endif %}"
injections:
- into: src/controllers/mod.rs
  append: true
  content: "pub mod {{ file_name }};"
- into: src/routes.rs
  after: "fn draw\\("
  content: |2-
        routes.scope("/api/{{ file_name | plural }}", |api| {
            api.get("/", controllers::{{ file_name }}::index);
            {%- for action in actions %}
            api.{{ action.verb }}("{{ action.path }}", controllers::{{ file_name }}::{{ action.name }});
            {%- endfor %}
        });
---
#![allow(clippy::missing_errors_doc)]
#![allow(clippy::unnecessary_struct_initialization)]
#![allow(clippy::unused_async)]
use loco_rs::prelude::*;

#[debug_handler]
pub async fn index({% if extractor %}_auth: auth::JWT, {% endif %}State(_ctx): State<AppContext>) -> Result<Response> {
    format::empty()
}
{%- for action in actions %}

#[debug_handler]
pub async fn {{action.name}}({% if extractor %}_auth: auth::JWT, {% endif %}{% if action.member %}Path(_id): Path<i64>, {% endif %}State(_ctx): State<AppContext>) -> Result<Response> {
    format::empty()
}
{%- endfor %}
