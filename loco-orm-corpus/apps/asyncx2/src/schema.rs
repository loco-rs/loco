//! asyncx2 (D2110): authors and posts for the background forms with preloads; `Ghost` has no table.

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;

pub struct CreateTables;

impl Change for CreateTables {
    fn change(&self, s: &mut Schema) {
        s.create_table("authors", |t| {
            t.id();
            t.string("name").limit(20);
        });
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
        Migrations::new().add(20260401000001, "create_asyncx2", CreateTables),
    )
    .up()
    .await
    .expect("migrate");
}

#[model]
#[has_many(posts: Post)]
pub struct Author {
    pub id: Id<Author>,
    pub name: String,
}

#[model]
#[belongs_to(author: Author)]
pub struct Post {
    pub id: Id<Post>,
    pub author_id: Id<Author>,
    pub title: String,
    pub views: i32,
    pub published: bool,
}

#[model(table_name = "ghosts")]
pub struct Ghost {
    pub id: Id<Ghost>,
}
