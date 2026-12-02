use loco_orm::migrate::prelude::*;

pub struct Migration;
impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("w4m_authors", |t| {
            t.id();
            t.string("name").limit(100);
            t.timestamps();
        });
    }
}
