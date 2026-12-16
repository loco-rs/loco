//! Asyncq (D1886): posts, read through the background forms. `Ghost` is a model whose table does not
//! exist, for the errors that surface when the result is read.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateAsyncq;

impl Change for CreateAsyncq {
    fn change(&self, s: &mut Schema) {
        s.create_table("posts", |t| {
            t.id();
            t.big_integer("author_id");
            t.string("title").limit(20);
            t.integer("views");
            t.boolean("published");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260401000001, "create_asyncq", CreateAsyncq),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: i64,
    pub title: String,
    pub views: i32,
    pub published: bool,
}

#[model(table_name = "ghosts")]
pub struct Ghost {
    pub id: Id<Ghost>,
}
