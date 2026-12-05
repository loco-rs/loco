use loco_orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("comments", |t| {
            t.id();
            t.references("post_id", "posts").on_delete(OnDelete::Cascade);
            t.references("author_id", "users").on_delete(OnDelete::Cascade);
            t.text("body");
            t.boolean("approved").default(false);
            t.timestamps();
        });
    }
}
