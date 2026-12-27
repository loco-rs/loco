{% set mig_ts = ts | date(format="%Y%m%d_%H%M%S") -%}
{% set mig_name = name | snake_case -%}
{% set plural_snake = table | plural | snake_case -%}
{% set module_name = "m" ~ mig_ts ~ "_" ~ mig_name -%}
to: "src/migrations/{{module_name}}.rs"
skip_glob: "src/migrations/m????????_??????_{{mig_name}}.rs"
message: "Migration `{{mig_name}}` added! Apply it with `$ cargo loco db migrate`."
injections:
- into: "src/migrations/mod.rs"
  at: migrations
  content: "    {{module_name}},"
---
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, {% if not (columns or references or morphs) %}_{% endif %}s: &mut Schema) {
        {%- for c in columns %}
        s.add_column("{{plural_snake}}", "{{c.name}}", |c| {
            c.{{c.method}}({{c.args}}){{c.mods}};
        });
        {%- endfor %}
        {%- for r in references %}
        s.add_reference("{{plural_snake}}", "{{r.fk}}", "{{r.table}}").foreign_key(true){% if r.nullable %}.null(){% endif %}{% if r.unique %}.index(false){% endif %};
        {%- if r.unique %}
        s.add_index("{{plural_snake}}", ["{{r.fk}}"]).unique();
        {%- endif %}
        {%- endfor %}
        {%- for m in morphs %}
        s.add_morph("{{plural_snake}}", "{{m.name}}", |_| {});
        {%- endfor %}
    }
}
