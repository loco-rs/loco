//! Migrations and models, written from the guide alone.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreatePosts;

impl Change for CreatePosts {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.string("title").limit(60);
            t.boolean("published").default(false);
            t.integer("views").null();
            t.integer("score").default(0);
            t.timestamp("created_at");
            t.timestamp("updated_at");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260301000001, "create_posts", CreatePosts),
    )
    .up()
    .await
    .expect("migrate");
}

/// Callback order, recorded as the callbacks run (the Ruby twin appends to a global array).
pub static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn log(event: &str) {
    HISTORY.lock().expect("history").push(event.to_owned());
}
pub fn take_history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().expect("history"))
}

#[model(table_name = "posts", callbacks)]
pub struct Post {
    pub id: Id<Post>,
    #[validate(presence, length(minimum = 3, maximum = 40))]
    pub title: String,
    #[column(default)]
    pub published: bool,
    pub views: Option<i32>,
    #[column(default)]
    pub score: i32,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

impl Callbacks for Post {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .before_validation(|_| {
                log("before_validation");
                Ok(())
            })
            .after_validation(|_| {
                log("after_validation");
                Ok(())
            })
            .before_save(|_| {
                log("before_save");
                Ok(())
            })
            .before_create(|_| {
                log("before_create");
                Ok(())
            })
            .after_create(|_| {
                log("after_create");
                Ok(())
            })
            .before_update(|_| {
                log("before_update");
                Ok(())
            })
            .after_update(|_| {
                log("after_update");
                Ok(())
            })
            .after_save(|_| {
                log("after_save");
                Ok(())
            })
            .after_commit(|_, _| log("after_commit"));
    }
}
