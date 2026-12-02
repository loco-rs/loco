to: src/dtos/{{ snake_plural }}.rs
skip_exists: true
message: "DTO `{{ pascal_singular }}Dto` was added successfully."
injections:
- into: src/dtos/mod.rs
  append: true
  content: "pub mod {{ snake_plural }};"
---
{% if has_db_rules %}use loco_rs::prelude::{Rules, ValidateWith};
{% endif %}{% if prelude_use %}{{ prelude_use }}
{% endif %}{% if has_unique_rules %}use sea_orm::DatabaseConnection;
{% endif %}use ts_rs::TS;
{% if has_unique_rules %}
use crate::models::_entities::{{ snake_plural }}::Column;
{% endif %}
{% for e in enums %}#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, TS)]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}#[serde(rename_all = "snake_case")]
pub enum {{ e.enum_type }} {
{% for v in e.variants %}    {{ v.variant }},
{% endfor %}}

impl From<String> for {{ e.enum_type }} {
    fn from(value: String) -> Self {
        match value.as_str() {
{% for v in e.match_arms %}            "{{ v.value }}" => Self::{{ v.variant }},
{% endfor %}            _ => Self::{{ e.fallback_variant }},
        }
    }
}

impl {{ e.enum_type }} {
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
{% for v in e.variants %}            Self::{{ v.variant }} => "{{ v.value }}",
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
    pub created_at: DateTimeWithTimeZone,
    #[ts(type = "string")]
    pub updated_at: DateTimeWithTimeZone,
{% endif %}}

impl From<crate::models::_entities::{{ snake_plural }}::Model> for {{ pascal_singular }}Dto {
    fn from(m: crate::models::_entities::{{ snake_plural }}::Model) -> Self {
        Self {
            id: m.id,
{% for f in fields %}            {{ f.field_name }}: {{ f.from_expr }},
{% endfor -%}{% if with_tz %}            created_at: m.created_at,
            updated_at: m.updated_at,
{% endif %}        }
    }
}

// The `validate` rules run in the handler's `Valid`/`ValidWith` extractor,
// before the handler body. Add your own next to the generated ones.
#[derive(serde::Serialize, serde::Deserialize, validator::Validate, TS)]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}pub struct Create{{ pascal_singular }} {
{% for f in fields %}{% if f.validate_attr %}    {{ f.validate_attr }}
{% endif %}{% if f.ts_override %}    #[ts(type = "{{ f.ts_override }}")]
{% endif %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endfor %}}

#[derive(serde::Serialize, serde::Deserialize, validator::Validate, TS)]
{% if frontend %}#[ts(export, export_to = "../frontend/src/bindings/")]
{% endif %}pub struct Update{{ pascal_singular }} {
{% for f in fields %}{% if f.validate_attr %}    {{ f.validate_attr }}
{% endif %}{% if f.ts_override %}    #[ts(type = "{{ f.ts_override }}")]
{% endif %}    pub {{ f.field_name }}: {{ f.rust_type }},
{% endfor %}}
{% if has_db_rules %}
// Rules that need the database. They run after the `validate` rules pass.
// A uniqueness rule is a courtesy to the caller: keep the unique index, which
// is what holds when two requests race.
impl ValidateWith for Create{{ pascal_singular }} {
    async fn validate_with(&self, rules: &mut Rules<'_>) -> loco_rs::Result<()> {
{{ create_rules }}        Ok(())
    }
}
{% if has_unique_rules %}
impl Update{{ pascal_singular }} {
    /// The database rules for updating row `id`. The id comes from the path,
    /// which an extractor for the body cannot see, so the handler calls this.
    ///
    /// # Errors
    ///
    /// `Error::Validation` when a rule fails; the query's error when it
    /// cannot be checked.
    pub async fn validate_for(&self, db: &DatabaseConnection, id: i64) -> loco_rs::Result<()> {
        let mut rules = Rules::new(db);
{{ update_rules }}        Ok(rules.finish()?)
    }
}
{% else %}
impl ValidateWith for Update{{ pascal_singular }} {
    async fn validate_with(&self, rules: &mut Rules<'_>) -> loco_rs::Result<()> {
{{ update_rules }}        Ok(())
    }
}
{% endif %}{% endif %}