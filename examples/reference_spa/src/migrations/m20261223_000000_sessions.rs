use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("sessions", |t| {
            t.id();
            t.references("user_id", "users").foreign_key(true);
            t.string("token").unique();
            t.string("ip_address").null();
            t.string("user_agent").null();
            t.timestamps();
        });
    }
}
