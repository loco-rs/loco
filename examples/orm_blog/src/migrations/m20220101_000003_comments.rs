use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("comments", |t| {
            t.id();
            // No database cascade: `dependent = delete` on `Post::comments` removes them.
            t.references("post_id", "posts").foreign_key(true);
            t.references("author_id", "users").foreign_key(true).on_delete(OnDelete::Cascade);
            t.text("body");
            t.boolean("approved").default(false);
            t.timestamps();
        });
    }
}
