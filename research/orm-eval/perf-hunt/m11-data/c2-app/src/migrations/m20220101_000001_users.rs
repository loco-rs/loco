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
            t.string("reset_token").null();
            t.timestamp("reset_sent_at").null();
            t.string("email_verification_token").null();
            t.timestamp("email_verification_sent_at").null();
            t.timestamp("email_verified_at").null();
            t.string("magic_link_token").null();
            t.timestamp("magic_link_expiration").null();
            t.timestamps();
        });
    }
}
