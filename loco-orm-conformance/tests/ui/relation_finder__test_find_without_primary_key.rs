// finder_test.rb:1935 `Matey.find(1)` raises `UnknownPrimaryKey`. A `key = none` model is not `Keyed`: it has no `find`.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

#[model(table_name = "mateys", primary_key = none)]
pub struct Matey {
    pub name: String,
}

async fn find(db: &Db) -> Result<Matey> {
    Matey::find(1, db).await
}

fn main() {}
