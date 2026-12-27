//! Statements (XF, D1901): one table.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateStatements;

impl Change for CreateStatements {
    fn change(&self, s: &mut Schema) {
        s.create_table("widgets", |t| {
            t.id();
            t.string("name").limit(20);
            t.integer("qty");
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000014, "create_statements", CreateStatements),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
    pub qty: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
