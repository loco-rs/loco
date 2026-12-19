to: src/dtos/{{ snake_plural }}.rs
skip_exists: true
message: "DTO `{{ pascal_singular }}Dto` was added successfully."
injections:
- into: src/dtos/mod.rs
  append: true
  content: "pub mod {{ snake_plural }};"
---
{% if prelude_use %}{{ prelude_use }}
{% endif %}use ts_rs::TS;

{% for e in enums %}#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, TS)]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}#[serde(rename_all = "snake_case")]
pub enum {{ e.enum_type }} {
{% for v in e.variants %}    {{ v.variant }},
{% endfor %}}

impl From<crate::models::{{ snake_plural }}::{{ e.enum_type }}> for {{ e.enum_type }} {
    fn from(value: crate::models::{{ snake_plural }}::{{ e.enum_type }}) -> Self {
        match value {
{% for v in e.variants %}            crate::models::{{ snake_plural }}::{{ e.enum_type }}::{{ v.variant }} => Self::{{ v.variant }},
{% endfor %}        }
    }
}

impl From<{{ e.enum_type }}> for crate::models::{{ snake_plural }}::{{ e.enum_type }} {
    fn from(value: {{ e.enum_type }}) -> Self {
        match value {
{% for v in e.variants %}            {{ e.enum_type }}::{{ v.variant }} => Self::{{ v.variant }},
{% endfor %}        }
    }
}

{% endfor -%}
#[derive(serde::Serialize, serde::Deserialize, TS)]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}pub struct {{ pascal_singular }}Dto {
    #[ts(type = "number")]
    pub id: i64,
{% for f in fields %}{% if f.ts_override %}    #[ts(type = "{{ f.ts_override }}")]
{% endif %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endfor -%}{% if with_tz %}    #[ts(type = "string")]
    pub created_at: Timestamp,
    #[ts(type = "string")]
    pub updated_at: Timestamp,
{% endif %}}

impl From<crate::models::{{ snake_plural }}::{{ pascal_singular }}> for {{ pascal_singular }}Dto {
    fn from(m: crate::models::{{ snake_plural }}::{{ pascal_singular }}) -> Self {
        Self {
            id: m.id.into_inner(),
{% for f in fields %}            {{ f.field_name }}: {{ f.from_expr }},
{% endfor -%}{% if with_tz %}            created_at: m.created_at,
            updated_at: m.updated_at,
{% endif %}        }
    }
}

// What the model's own rules (`#[validate(..)]` on its fields) cannot say is
// not here either: presence and uniqueness are checked by the model when the
// row is written, and a failure comes back as a 422 with the field's messages.
#[derive(serde::Serialize, serde::Deserialize, TS)]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}pub struct Create{{ pascal_singular }} {
{% for f in fields %}{% if not f.owner %}{% if f.ts_override %}    #[ts(type = "{{ f.ts_override }}")]
{% endif %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endif %}{% endfor %}}

#[derive(serde::Serialize, serde::Deserialize, TS)]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}pub struct Update{{ pascal_singular }} {
{% for f in fields %}{% if not f.owner %}{% if f.ts_override %}    #[ts(type = "{{ f.ts_override }}")]
{% endif %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endif %}{% endfor %}}
