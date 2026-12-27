to: src/controllers/{{ file }}.rs
skip_exists: true
message: "Controller `{{ module_name }}` was added successfully. {% if actions %}It answers {% for action in actions %}{{ action.verb | upper }} {{ action.path }}{% if not loop.last %}, {% endif %}{% endfor %}. Change a verb or a path in `src/routes.rs`.{% if closed %} Its routes require a signed-in user.{% endif %}{% else %}It has no actions: name some after it, or write them and draw their routes in `src/routes.rs`.{% endif %}"
injections:
- into: src/controllers/{{ folder }}
  append: true
  content: "pub mod {{ file_name }};"
{% if routes -%}
- into: src/routes.rs
  at: routes
  content: |2-
{{ routes }}
{% endif -%}
---
{% if actions -%}
//! The pages of `{{ file }}`, in `assets/views/{{ file }}/`.

use loco_rs::prelude::*;
{%- for action in actions %}

pub async fn {{ action.name }}({% if action.member %}Path(_id): Path<i64>, {% endif %}{% if action.page %}ViewEngine(v): ViewEngine<TeraView>{% endif %}) -> Result<Response> {
    {% if action.page %}format::view(&v, "{{ action.page }}", data!({})){% else %}format::empty(){% endif %}
}
{%- endfor %}
{% else -%}
//! No action yet. Each one is a `pub async fn` here, a line in `src/routes.rs` and, for a page, a
//! template in `assets/views/{{ file }}/`.
{% endif -%}
