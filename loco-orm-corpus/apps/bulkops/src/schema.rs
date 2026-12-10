//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateBulkops;

impl Change for CreateBulkops {
    fn change(&self, s: &mut Schema) {
        s.create_table("teams", |t| {
            t.id();
            t.string("name").limit(16);
            t.unique("name");
        });
        s.create_table("members", |t| {
            t.id();
            t.big_integer("team_id");
            t.string("email").limit(40);
            t.string("name").limit(40);
            t.integer("score").default(0);
            t.integer("visits").default(0);
            t.boolean("active").default(true);
            t.timestamps();
            t.unique("email");
            t.index("team_id");
            t.foreign_key("team_id", "teams", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_bulkops", CreateBulkops),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(members: Member)]
pub struct Team {
    pub id: Id<Team>,
    pub name: String,
}

#[model]
#[belongs_to(team: Team)]
pub struct Member {
    pub id: Id<Member>,
    pub team_id: Id<Team>,
    pub email: String,
    pub name: String,
    pub score: i32,
    pub visits: i32,
    pub active: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
