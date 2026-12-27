use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.references("user_id", "users").foreign_key(true);
            t.string("title");
            t.text("body");
            t.timestamp("published_at").null();
            t.timestamps();
        });
    }
}
