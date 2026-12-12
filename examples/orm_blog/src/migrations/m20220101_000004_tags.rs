use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("tags", |t| {
            t.id();
            t.string("name").unique();
            t.string("slug").unique();
            t.timestamps();
        });
        // `posts_tags`: `post_id` and `tag_id`, no key of its own.
        s.create_join_table("posts", "tags", |t| {
            t.index(["post_id", "tag_id"]).unique();
        });
    }
}
