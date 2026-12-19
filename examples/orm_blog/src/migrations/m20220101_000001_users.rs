use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("users", |t| {
            t.id();
            t.uuid("pid");
            t.string("email").unique();
            t.string("password");
            t.string("api_key").unique();
            t.string("name");
            t.timestamps();
        });
    }
}
