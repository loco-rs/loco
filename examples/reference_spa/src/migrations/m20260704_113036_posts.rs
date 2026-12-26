use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title");
            t.text("content");
            t.string("status");
            t.decimal("price", 16, 4);
            t.timestamp("published_at").null();
            t.timestamps();
        });
    }
}
