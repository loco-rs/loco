//! Cachekeyx (XF, D2504): shops and notes; the notes table is read by four models with different cache settings.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateCachekeyx;

impl Change for CreateCachekeyx {
    fn change(&self, s: &mut Schema) {
        s.create_table("shops", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("notes", |t| {
            t.id();
            t.big_integer("shop_id");
            t.string("title").limit(20);
            t.timestamp("created_at");
            t.timestamp("updated_at").null();
            t.timestamp("edited_at").null();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261210000018, "create_cachekeyx", CreateCachekeyx),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(notes: Note)]
pub struct Shop {
    pub id: Id<Shop>,
    pub name: String,
}

#[model]
#[belongs_to(shop: Shop)]
pub struct Note {
    pub id: Id<Note>,
    pub shop_id: Id<Shop>,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Option<Timestamp>,
    #[timestamp(none)]
    pub edited_at: Option<Timestamp>,
}

#[model(table_name = "notes", cache_versioning, cache_timestamp_format = number, collection_cache_versioning)]
pub struct VNote {
    pub id: Id<VNote>,
    pub shop_id: i64,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Option<Timestamp>,
    #[timestamp(none)]
    pub edited_at: Option<Timestamp>,
}

#[model(table_name = "notes", cache_key = "docs/notes")]
pub struct DNote {
    pub id: Id<DNote>,
    pub shop_id: i64,
    pub title: String,
    pub created_at: Timestamp,
    pub updated_at: Option<Timestamp>,
    #[timestamp(none)]
    pub edited_at: Option<Timestamp>,
}
