use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.add_column("users", "name", |c| {
            c.string().null();
        });
    }
}
