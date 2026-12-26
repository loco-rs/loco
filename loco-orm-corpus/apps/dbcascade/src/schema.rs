//! Migrations and models, written from the guide alone.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::{Migrator, OnDelete};
use loco_orm::prelude::*;

pub struct CreateDbcascade;

impl Change for CreateDbcascade {
    fn change(&self, s: &mut Schema) {
        s.create_table("parents", |t| {
            t.id();
            t.string("name").limit(16);
        });
        s.create_table("kids_cascade", |t| {
            t.id();
            t.bigint("parent_id");
            t.foreign_key("parents")
                .column("parent_id")
                .on_delete(OnDelete::Cascade)
                .on_update(OnDelete::Cascade);
        });
        s.create_table("kids_nullify", |t| {
            t.id();
            t.bigint("parent_id").null();
            t.foreign_key("parents")
                .column("parent_id")
                .on_delete(OnDelete::SetNull);
        });
        s.create_table("kids_restrict", |t| {
            t.id();
            t.bigint("parent_id");
            t.foreign_key("parents")
                .column("parent_id")
                .on_delete(OnDelete::Restrict)
                .on_update(OnDelete::Restrict);
        });
        s.create_table("kids_noaction", |t| {
            t.id();
            t.bigint("parent_id");
            t.foreign_key("parents")
                .column("parent_id")
                .on_delete(OnDelete::NoAction);
        });
        s.create_table("kids_both", |t| {
            t.id();
            t.bigint("parent_id");
            t.foreign_key("parents")
                .column("parent_id")
                .on_delete(OnDelete::Cascade);
        });
        s.create_table("kids_deferred", |t| {
            t.id();
            t.bigint("parent_id");
            t.foreign_key("parents").column("parent_id").deferrable();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_dbcascade", CreateDbcascade),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(boths: KidBoth, foreign_key = parent_id, dependent = delete)]
pub struct Parent {
    pub id: Id<Parent>,
    pub name: String,
}

#[model(table_name = "kids_cascade")]
pub struct KidCascade {
    pub id: Id<KidCascade>,
    pub parent_id: Id<Parent>,
}

#[model(table_name = "kids_nullify")]
pub struct KidNullify {
    pub id: Id<KidNullify>,
    pub parent_id: Option<Id<Parent>>,
}

#[model(table_name = "kids_restrict")]
pub struct KidRestrict {
    pub id: Id<KidRestrict>,
    pub parent_id: Id<Parent>,
}

#[model(table_name = "kids_noaction")]
pub struct KidNoAction {
    pub id: Id<KidNoAction>,
    pub parent_id: Id<Parent>,
}

#[model(table_name = "kids_both")]
pub struct KidBoth {
    pub id: Id<KidBoth>,
    pub parent_id: Id<Parent>,
}

#[model(table_name = "kids_deferred")]
pub struct KidDeferred {
    pub id: Id<KidDeferred>,
    pub parent_id: Id<Parent>,
}
