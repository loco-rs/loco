use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("comments", |t| {
            t.id();
            t.text("body");
            t.references("post_id", "posts").foreign_key(true);
            t.references("author_id", "users").foreign_key(true);
            t.timestamps();
        });
    }
}
