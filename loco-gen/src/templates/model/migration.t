{% set mig_ts = ts | date(format="%Y%m%d_%H%M%S") -%}
{% set plural_snake = name | plural | snake_case -%}
{% set module_name = "m" ~ mig_ts ~ "_create_" ~ plural_snake -%}
to: "src/migrations/{{module_name}}.rs"
{% if made %}skip_glob: "src/migrations/m????????_??????_create_{{plural_snake}}.rs"
{% endif -%}
message: "Migration for `{{name}}` added! Apply it with `$ cargo loco db migrate`."
injections:
- into: "src/migrations/mod.rs"
  at: migrations
  content: "    {{module_name}},"
---
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("{{plural_snake}}", |t| {
            t.id();
            {%- for c in columns %}
            t.{{c.method}}("{{c.name}}"{% if c.args %}, {{c.args}}{% endif %}){{c.mods}};
            {%- endfor %}
            {%- for r in references %}
            t.references("{{r.fk}}", "{{r.table}}").foreign_key(true){% if r.nullable %}.null(){% endif %}{% if r.unique %}.index(false){% endif %};
            {%- if r.unique %}
            t.index(["{{r.fk}}"]).unique();
            {%- endif %}
            {%- endfor %}
            {%- for m in morphs %}
            t.morph("{{m.name}}");
            {%- endfor %}
            {%- if with_tz %}
            t.timestamps();
            {%- endif %}
        });
    }
}
