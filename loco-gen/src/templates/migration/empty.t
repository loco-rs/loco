{% set mig_ts = ts | date(format="%Y%m%d_%H%M%S") -%}
{% set mig_name = name | snake_case -%}
{% set module_name = "m" ~ mig_ts ~ "_" ~ mig_name -%}
to: "src/migrations/{{module_name}}.rs"
skip_glob: "src/migrations/m????????_??????_{{mig_name}}.rs"
message: "Empty migration `{{mig_name}}` created: the name `{{name}}` does not say what to change, so write it in `src/migrations/{{module_name}}.rs` before you run `cargo loco db migrate`. Names Loco understands: CreateMovies, AddNameToUsers, RemoveNameFromUsers, AddUserRefToPosts, RenameTitleToNameOnMovies, CreateJoinTableUsersAndGroups."
injections:
- into: "src/migrations/mod.rs"
  at: migrations
  content: "    {{module_name}},"
---
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, _s: &mut Schema) {
        // Write the change with the schema DSL, on `s`: `s.create_table`,
        // `s.add_column`, `s.rename_column`, `s.add_reference`, ... It is
        // reversed automatically on rollback.
    }
}
