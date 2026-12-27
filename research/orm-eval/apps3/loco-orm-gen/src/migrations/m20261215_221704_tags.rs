use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("tags", |t| {
            t.id();
            t.string("name").unique();
            t.timestamps();
        });
    }
}
