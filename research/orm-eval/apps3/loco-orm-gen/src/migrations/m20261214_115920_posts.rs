use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(200);
            t.string("slug").unique();
            t.text("body");
            t.timestamp("published_at").null().index();
            t.integer("comments_count").default(0);
            t.references("author_id", "users").foreign_key(true);
            t.timestamps();
        });
    }
}
