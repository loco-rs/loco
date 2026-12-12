use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.references("author_id", "users").foreign_key(true).on_delete(OnDelete::Cascade);
            t.string("title").limit(200);
            t.string("slug").unique();
            t.text("body");
            t.string("status").default("draft");
            t.timestamp("published_at").null();
            t.integer("comments_count").default(0);
            t.integer("reading_minutes").null();
            t.timestamps();
            t.index(["status", "published_at"]);
        });
    }
}
