//! Migrations and the models. Every `after_commit` appends its name to `LOG`; the steps print the log.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub fn log(event: impl Into<String>) {
    LOG.lock().unwrap().push(event.into());
}

pub fn take_log() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}

pub struct CreateAll;

impl Change for CreateAll {
    fn change(&self, s: &mut Schema) {
        s.create_table("sites", |t| {
            t.id();
            t.string("name").limit(40);
            t.integer("pages_count").default(0);
            t.datetime("touched_at").null();
            t.timestamps();
        });
        s.create_table("pages", |t| {
            t.id();
            t.integer("site_id");
            t.string("title").limit(40);
            t.integer("notes_count").default(0);
            t.datetime("edited_at").null();
            t.datetime("reviewed_at").null();
            t.timestamps();
        });
        s.create_table("notes", |t| {
            t.id();
            t.integer("page_id");
            t.string("body").limit(40);
            t.timestamps();
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_all", CreateAll),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Site {
    pub id: Id<Site>,
    pub name: String,
    pub pages_count: i32,
    pub touched_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// `has_many :notes, dependent: :destroy`; an `after_commit` that touches the site's `touched_at`.
#[model(callbacks)]
#[belongs_to(site: Site, counter_cache = pages_count, touch)]
#[has_many(notes: Note, foreign_key = page_id, dependent = delete)]
pub struct Page {
    pub id: Id<Page>,
    pub site_id: Id<Site>,
    pub title: String,
    pub notes_count: i32,
    pub edited_at: Option<Timestamp>,
    pub reviewed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Page {
    fn callbacks(chain: &mut Chain<Self>) {
        chain.after_touch(|row| {
            log(format!("page:after_touch:{}", row.title));
            Ok(())
        });
        chain.after_commit(|row, op| log(format!("page:after_commit:{op:?}:{}", row.title)));
    }

    async fn after_commit_in(&self, _op: Op, db: &Db) -> Result<()> {
        let site = Site::find(self.site_id, db).await?;
        site.touch_columns(Site::touched_at, db).await?;
        Ok(())
    }
}

#[model]
#[belongs_to(page: Page, counter_cache = notes_count, touch)]
pub struct Note {
    pub id: Id<Note>,
    pub page_id: Id<Page>,
    pub body: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}
