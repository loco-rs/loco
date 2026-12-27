use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.add_column("users", "name", |c| {
            c.string().null();
        });
        s.add_column("users", "api_key", |c| {
            c.string().null();
        });
        s.add_index("users", "api_key").unique();
    }
}
