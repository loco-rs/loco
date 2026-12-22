{% set mig_ts = ts | date(format="%Y%m%d_%H%M%S") -%}
{% set module_name = "m" ~ mig_ts ~ "_create_users_and_sessions" -%}
to: "src/migrations/{{module_name}}.rs"
skip_glob: "src/migrations/m????????_??????_create_users_and_sessions.rs"
message: "Migration `create_users_and_sessions` added! Apply it with `$ cargo loco db migrate`."
injections:
- into: "src/migrations/mod.rs"
  before: "inject-above"
  content: "    {{module_name}},"
---
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.string("email").unique();
            t.string("password_digest");
            t.timestamps();
        });
        s.create_table("sessions", |t| {
            t.id();
            t.references("user_id", "users").foreign_key(true);
            t.string("token").unique();
            t.string("ip_address").null();
            t.string("user_agent").null();
            t.timestamps();
        });
    }
}
