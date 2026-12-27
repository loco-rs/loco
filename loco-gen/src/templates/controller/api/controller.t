{% set file_name = name |  snake_case -%}
{% set module_name = file_name | pascal_case -%}
to: src/controllers/{{ file_name }}.rs
skip_exists: true
message: "Controller `{{module_name}}` was added successfully. It answers GET /api/{{ file_name | plural }}{% for action in actions %}, {{ action.verb | upper }} /api/{{ file_name | plural }}{% if action.path != "/" %}{{ action.path }}{% endif %}{% endfor %}. Change a verb or a path in `src/routes.rs`.{% if closed %} Its routes require a signed-in user.{% endif %}"
injections:
- into: src/controllers/mod.rs
  append: true
  content: "pub mod {{ file_name }};"
- into: src/routes.rs
  at: routes
  content: |2-
{% if open %}        // Open to anyone: drop `allow_unauthenticated` to require a signed-in user.
        routes.allow_unauthenticated(|open| {
            open.scope("/api/{{ file_name | plural }}", |api| {
                api.get("/", controllers::{{ file_name }}::index);
                {%- for action in actions %}
                api.{{ action.verb }}("{{ action.path }}", controllers::{{ file_name }}::{{ action.name }});
                {%- endfor %}
            });
        });{% else %}        routes.scope("/api/{{ file_name | plural }}", |api| {
            api.get("/", controllers::{{ file_name }}::index);
            {%- for action in actions %}
            api.{{ action.verb }}("{{ action.path }}", controllers::{{ file_name }}::{{ action.name }});
            {%- endfor %}
        });{% endif %}
---
use loco_rs::prelude::*;

pub async fn index(State(_ctx): State<AppContext>) -> Result<Response> {
    format::empty()
}
{%- for action in actions %}

pub async fn {{action.name}}({% if action.member %}Path(_id): Path<i64>, {% endif %}State(_ctx): State<AppContext>) -> Result<Response> {
    format::empty()
}
{%- endfor %}
