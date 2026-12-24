to: src/views/{{ snake_plural }}.rs
skip_exists: true
message: "View `{{ pascal_singular }}View` was added successfully."
injections:
- into: src/views/mod.rs
  append: true
  content: "pub mod {{ snake_plural }};"
{%- if owned_by %}
- into: src/models/{{ model_module }}.rs
  append: true
  skip_if: "fn owned_by"
  content: |2-

    impl {{ pascal_singular }} {
        /// The {{ human_singular }} if it is `user`'s.
        ///
        /// # Errors
        ///
        /// `Error::NotFound` (a 404) when it is someone else's.
        pub fn owned_by(self, user: &User) -> Result<Self> {
            if {{ owned_by }} {
                Ok(self)
            } else {
                Err(Error::NotFound)
            }
        }
    }
{%- endif %}
---
{% if prelude_use %}{{ prelude_use }}
{% endif %}{% if typescript %}use ts_rs::TS;
{% endif %}
use crate::models::{{ model_module }}::{% if enums %}{self, {{ pascal_singular }}}{% else %}{{ pascal_singular }}{% endif %};

{% for e in enums %}#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize{% if typescript %}, TS{% endif %})]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}#[serde(rename_all = "snake_case")]
pub enum {{ e.enum_type }} {
{% for v in e.variants %}    {{ v.variant }},
{% endfor %}}

impl From<{{ model_module }}::{{ e.enum_type }}> for {{ e.enum_type }} {
    fn from(value: {{ model_module }}::{{ e.enum_type }}) -> Self {
        match value {
{% for v in e.variants %}            {{ model_module }}::{{ e.enum_type }}::{{ v.variant }} => Self::{{ v.variant }},
{% endfor %}        }
    }
}

impl From<{{ e.enum_type }}> for {{ model_module }}::{{ e.enum_type }} {
    fn from(value: {{ e.enum_type }}) -> Self {
        match value {
{% for v in e.variants %}            {{ e.enum_type }}::{{ v.variant }} => Self::{{ v.variant }},
{% endfor %}        }
    }
}

{% endfor -%}
#[derive(serde::Serialize, serde::Deserialize{% if typescript %}, TS{% endif %})]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}pub struct {{ pascal_singular }}View {
{% if typescript %}    #[ts(type = "number")]
{% endif %}    pub id: i64,
{% for f in fields %}{% if typescript and f.ts_override %}    #[ts(type = "{{ f.ts_override }}")]
{% endif %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endfor -%}{% if with_tz %}{% if typescript %}    #[ts(type = "string")]
{% endif %}    pub created_at: Timestamp,
{% if typescript %}    #[ts(type = "string")]
{% endif %}    pub updated_at: Timestamp,
{% endif %}}

impl {{ pascal_singular }}View {
    #[must_use]
    pub fn new({{ item }}: &{{ pascal_singular }}) -> Self {
        Self {
            id: {{ item }}.id.into_inner(),
{% for f in fields %}            {{ f.field_name }}: {{ f.from_expr }},
{% endfor -%}{% if with_tz %}            created_at: {{ item }}.created_at,
            updated_at: {{ item }}.updated_at,
{% endif %}        }
    }
}
