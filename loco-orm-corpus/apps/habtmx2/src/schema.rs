//! Habtmx2 (XJ, D2901): a join table with its own name and key names, a scope on a habtm.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateHabtmx2;

impl Change for CreateHabtmx2 {
    fn change(&self, s: &mut Schema) {
        s.create_table("writers", |t| {
            t.id();
            t.string("name").limit(20);
        });
        s.create_table("works", |t| {
            t.id();
            t.string("title").limit(20);
            t.boolean("published");
        });
        // No key, no id: the Rails habtm join table, named and keyed by hand.
        s.create_table("authorships", |t| {
            t.big_integer("writer_id");
            t.big_integer("work_id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20261211000001, "create_habtmx2", CreateHabtmx2),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_and_belongs_to_many(works: Work, join_table = "authorships", foreign_key = "writer_id", association_foreign_key = "work_id")]
#[has_and_belongs_to_many(published_works: Work, join_table = "authorships", foreign_key = "writer_id", association_foreign_key = "work_id", scope = Work::only_published)]
pub struct Writer {
    pub id: Id<Writer>,
    pub name: String,
}

#[model]
#[has_and_belongs_to_many(writers: Writer, join_table = "authorships", foreign_key = "work_id", association_foreign_key = "writer_id")]
pub struct Work {
    pub id: Id<Work>,
    pub title: String,
    pub published: bool,
}

impl Work {
    pub fn only_published(q: Query<Self>) -> Query<Self> {
        q.filter(Work::published.eq(true))
    }
}

#[model(table_name = "authorships", primary_key = (writer_id, work_id))]
pub struct Link {
    pub writer_id: i64,
    pub work_id: i64,
}
