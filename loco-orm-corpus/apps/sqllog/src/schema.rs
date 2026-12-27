//! Migrations and models for the `sqllog` corpus app: one table whose columns cover the bind kinds
//! the SQL log renders (string, nil, binary, date, timestamp, decimal, integer, array).

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateSqllog;

impl Change for CreateSqllog {
    fn change(&self, s: &mut Schema) {
        s.create_table("items", |t| {
            t.id();
            t.string("title").limit(64);
            t.text("body").null();
            t.binary("data").null();
            t.date("day").null();
            t.timestamp("at");
            t.integer("qty").default(0);
            t.decimal("price", 8, 2).null();
            t.boolean("flag").default(false);
        });
        s.on(Dialect::Postgres, |s| {
            s.execute("CREATE TABLE item_tags (id bigserial PRIMARY KEY, tags text[] NOT NULL)");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_sqllog", CreateSqllog),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Item {
    pub id: Id<Item>,
    pub title: String,
    pub body: Option<String>,
    pub data: Option<Vec<u8>>,
    pub day: Option<Date>,
    pub at: Timestamp,
    #[column(default)]
    pub qty: i32,
    pub price: Option<Decimal>,
    #[column(default)]
    pub flag: bool,
}

/// PostgreSQL only.
#[model(table_name = "item_tags")]
pub struct ItemTags {
    pub id: Id<ItemTags>,
    pub tags: Vec<String>,
}
