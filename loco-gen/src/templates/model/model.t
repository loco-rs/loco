{% set plural_snake = name | plural | snake_case -%}
{% set model = name | singular | pascal_case -%}
to: "src/models/{{plural_snake}}.rs"
skip_exists: true
message: "Model `{{model}}` added in `src/models/{{plural_snake}}.rs`."
injections:
- into: "src/models/mod.rs"
  append: true
  skip_if: "pub mod {{plural_snake}};"
  content: "pub mod {{plural_snake}};"
{% if lists_models -%}
- into: "src/app.rs"
  before: "// models-inject"
  skip_if: "models::{{plural_snake}}::{{model}}>"
  content: "        models.register::<crate::models::{{plural_snake}}::{{model}}>();"
{% endif -%}
{% for t in has_many_targets -%}
- into: "src/models/{{t.module}}.rs"
  before: "^pub struct {{t.model}} \\{"
  skip_if: "has_many\\({{plural_snake}}:"
  content: "#[has_many({{plural_snake}}: crate::models::{{plural_snake}}::{{model}}{% if t.custom_fk %}, foreign_key = {{t.fk}}{% endif %})]"
{% endfor -%}
---
{%- for i in imports %}
use super::{{i.module}}::{{i.model}};
{%- endfor %}
use loco_rs::prelude::*;
{%- for e in enums %}

#[db_enum(text, crate = loco_rs::orm)]
#[derive(serde::Deserialize)]
pub enum {{e.enum_name}} {
    {%- for v in e.enum_variants %}
    {{v}},
    {%- endfor %}
}
{%- endfor %}

#[model(crate = loco_rs::orm{% if with_tz %}, timestamps{% endif %})]
{%- if not morphs %}
#[derive(serde::Deserialize)]
{%- endif %}
{%- for r in references %}
#[belongs_to({{r.relation}}: {{r.model}}{% if r.custom_fk %}, foreign_key = {{r.fk}}{% endif %})]
{%- endfor %}
pub struct {{model}} {
    pub id: Id<{{model}}>,
    {%- for r in references %}
    pub {{r.fk}}: {% if r.nullable %}Option<Id<{{r.model}}>>{% else %}Id<{{r.model}}>{% endif %},
    {%- endfor %}
    {%- for c in columns %}
    {%- if c.validate %}
    {{c.validate}}
    {%- endif %}
    {%- if c.default %}
    #[column(default)]
    {%- endif %}
    pub {{c.name}}: {{c.rust_type}},
    {%- endfor %}
    {%- for m in morphs %}
    {%- if m.todo %}
    // TODO: name the models `{{m.name}}` can belong to, e.g. `#[polymorphic(Post, Article)]`.
    #[polymorphic()]
    {%- else %}
    #[polymorphic({% for t in m.targets %}{{t.model}}{% if not loop.last %}, {% endif %}{% endfor %})]
    {%- endif %}
    pub {{m.name}}: {{m.enum_name}},
    {%- endfor %}
}
