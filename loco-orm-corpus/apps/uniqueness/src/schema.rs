//! Migrations and models for the `uniqueness` corpus app: one `people` table, several models over
//! it that each validate one uniqueness rule, and one with only the database's unique index.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateUniqueness;

impl Change for CreateUniqueness {
    fn change(&self, s: &mut Schema) {
        s.create_table("people", |t| {
            t.id();
            t.string("email").limit(64);
            t.big_integer("org");
            t.string("handle").limit(32);
            t.string("nick").limit(32);
            t.string("code").limit(32).null();
            t.boolean("active").default(true);
            t.string("race_key").limit(32).null();
            t.unique("race_key");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_uniqueness", CreateUniqueness),
    )
    .up()
    .await
    .expect("migrate");
}

#[model(table_name = "people")]
pub struct ByEmail {
    pub id: Id<ByEmail>,
    #[validate(uniqueness)]
    pub email: String,
    pub org: i64,
    pub handle: String,
    pub nick: String,
    pub code: Option<String>,
    #[column(default)]
    pub active: bool,
    pub race_key: Option<String>,
}

#[model(table_name = "people")]
pub struct ByHandle {
    pub id: Id<ByHandle>,
    pub email: String,
    pub org: i64,
    #[validate(uniqueness(scope = org))]
    pub handle: String,
    pub nick: String,
    pub code: Option<String>,
    #[column(default)]
    pub active: bool,
    pub race_key: Option<String>,
}

#[model(table_name = "people")]
pub struct ByNick {
    pub id: Id<ByNick>,
    pub email: String,
    pub org: i64,
    pub handle: String,
    #[validate(uniqueness(case_insensitive))]
    pub nick: String,
    pub code: Option<String>,
    #[column(default)]
    pub active: bool,
    pub race_key: Option<String>,
}

#[model(table_name = "people")]
pub struct ByCode {
    pub id: Id<ByCode>,
    pub email: String,
    pub org: i64,
    pub handle: String,
    pub nick: String,
    #[validate(uniqueness(allow_null))]
    pub code: Option<String>,
    #[column(default)]
    pub active: bool,
    pub race_key: Option<String>,
}

#[model(table_name = "people")]
pub struct OnCreate {
    pub id: Id<OnCreate>,
    #[validate(uniqueness, on = create)]
    pub email: String,
    pub org: i64,
    pub handle: String,
    pub nick: String,
    pub code: Option<String>,
    #[column(default)]
    pub active: bool,
    pub race_key: Option<String>,
}

#[model(table_name = "people")]
pub struct ByActive {
    pub id: Id<ByActive>,
    pub email: String,
    pub org: i64,
    #[validate(uniqueness(conditions = active_rows))]
    pub handle: String,
    pub nick: String,
    pub code: Option<String>,
    #[column(default)]
    pub active: bool,
    pub race_key: Option<String>,
}

#[model(table_name = "people")]
pub struct Raced {
    pub id: Id<Raced>,
    pub email: String,
    pub org: i64,
    pub handle: String,
    pub nick: String,
    pub code: Option<String>,
    #[column(default)]
    pub active: bool,
    pub race_key: Option<String>,
}

fn active_rows(_: &Draft<'_, ByActive>) -> Cond<ByActive> {
    ByActive::active.eq(true).into()
}
