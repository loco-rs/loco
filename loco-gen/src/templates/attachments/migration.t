{% set mig_ts = ts | date(format="%Y%m%d_%H%M%S") -%}
{% set module_name = "m" ~ mig_ts ~ "_create_loco_attachments" -%}
to: "src/migrations/{{module_name}}.rs"
skip_glob: "src/migrations/m????????_??????_create_loco_attachments.rs"
message: "Migration for attachments added, and the routes that serve them drawn in `src/routes.rs`! Apply it with `$ cargo loco db migrate`, then declare `#[has_one_attached(avatar)]` or `#[has_many_attached(photos)]` on a model."
injections:
- into: "src/migrations/mod.rs"
  at: migrations
  content: "    {{module_name}},"
- into: "src/routes.rs"
  at: routes
  skip_if: "attachments::routes\\("
  content: "loco_rs::attachments::routes(routes);"
---
use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("loco_blobs", |t| {
            t.id();
            t.string("key").index().unique();
            t.string("filename");
            t.string("content_type").null();
            t.text("metadata").null();
            t.bigint("byte_size");
            t.string("checksum").null();
            t.timestamp("created_at");
        });
        s.create_table("loco_attachments", |t| {
            t.id();
            t.string("name");
            t.string("record_type");
            t.string("record_id");
            t.references("blob_id", "loco_blobs").foreign_key(true);
            t.timestamp("created_at");
            t.index(["record_type", "record_id", "name"]);
        });
    }
}
