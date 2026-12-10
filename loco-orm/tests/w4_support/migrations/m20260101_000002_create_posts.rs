use loco_orm::migrate::prelude::*;

pub struct Migration;
impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.create_table("w4m_posts", |t| {
            t.id();
            t.references("author_id", "w4m_authors").foreign_key(true)
                .on_delete(OnDelete::Cascade);
            t.string("title").limit(200);
            t.text("body").null();
            t.integer("votes").default(0);
            t.timestamps();
            t.index(["author_id", "created_at"]);
        });
    }
}
