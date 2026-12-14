{% set mig_ts = ts | date(format="%Y%m%d_%H%M%S") -%}
{% set mig_name = name | snake_case -%}
{% set module_name = "m" ~ mig_ts ~ "_" ~ mig_name -%}
to: "src/migrations/{{module_name}}.rs"
skip_glob: "src/migrations/*_{{mig_name}}.rs"
message: "Empty migration `{{mig_name}}` created: no schema change could be inferred from the name `{{name}}`, so `change` is unimplemented and `db migrate` will panic on it until you write it in `src/migrations/{{module_name}}.rs`. Names Loco understands: CreateMovies, AddNameToUsers, RemoveNameFromUsers, AddUserRefToPosts, RenameTitleToNameOnMovies, CreateJoinTableUsersAndGroups."
injections:
- into: "src/migrations/mod.rs"
  before: "inject-above"
  content: "    {{module_name}},"
---
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, _s: &mut Schema) {
        // Loco could not infer a schema change from the name `{{name}}`. Write
        // it with the schema DSL (`s.create_table`, `s.add_column`,
        // `s.rename_column`, `s.add_reference`, ...). `change` runs forward and
        // is reversed automatically on rollback. Until then `db migrate` panics
        // here rather than recording a migration that changed nothing.
        todo!("implement the `{{name}}` migration")
    }
}
