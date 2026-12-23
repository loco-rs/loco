use loco_rs::orm::migrate::{Change, Schema};

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("comments", |t| {
            t.id();
        });
    }
}
