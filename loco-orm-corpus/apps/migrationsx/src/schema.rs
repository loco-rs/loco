//! The baseline both sides start from: two tables and an index. The steps change them.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct Baseline;

impl Change for Baseline {
    fn change(&self, s: &mut Schema) {
        s.create_table("people", |t| {
            t.id();
            t.string("name").limit(40);
            t.integer("age").null();
            t.string("email").limit(60).null();
            t.text("bio").null();
            t.boolean("active").null();
        });
        s.add_index("people", "email");
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(40);
            t.integer("person_id").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "baseline", Baseline),
    )
    .up()
    .await
    .expect("migrate");
}
