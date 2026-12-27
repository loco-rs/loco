use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("tags", |t| {
            t.id();
            t.string("name").unique();
            t.timestamps();
        });
        s.create_join_table("posts", "tags", |t| {
            t.index(["post_id", "tag_id"]).unique();
        });
    }
}
