to: "src/mailers/{{module_name}}.rs"
skip_exists: true
message: "Mailer `{{struct_name}}` added in `src/mailers/{{module_name}}.rs`."
injections:
- into: "src/mailers/mod.rs"
  append: true
  skip_if: "pub mod {{ module_name }};"
  content: "pub mod {{ module_name }};"
---
use loco_rs::prelude::*;
{%- if actions %}
use serde::Serialize;
{%- endif %}

pub struct {{struct_name}};

impl Mailer for {{struct_name}} {}
{%- for action in actions %}

/// What the `{{action.name}}` templates see (`assets/views/{{module_name}}/`).
#[derive(Debug, Serialize)]
pub struct {{action.locals}} {
    pub greeting: String,
}
{%- endfor %}
{%- if actions %}

impl {{struct_name}} {
{%- for action in actions %}
{%- if not loop.first %}
{% endif %}
    /// Send it with `{{struct_name}}::{{action.name}}(&user.email).deliver_later(&ctx).await?`.
    pub fn {{action.name}}(to: &str) -> Mail<{{action.locals}}> {
        let locals = {{action.locals}} {
            greeting: "Hi".to_string(),
        };
        Self::mail("{{action.name}}", locals)
            .to(to)
            .subject("{{action.subject}}")
    }
{%- endfor %}
}
{%- endif %}
