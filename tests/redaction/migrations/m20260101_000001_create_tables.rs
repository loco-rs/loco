use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("patients", |t| {
            t.id();
            t.text("name");
            t.text("diagnosis").null();
            t.text("phone").null();
            t.text("api_key").unique();
            t.timestamps();
        });
        s.create_table("cards", |t| {
            t.id();
            t.text("holder");
            t.timestamps();
        });
    }
}
