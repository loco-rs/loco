// readonly_test.rb:40 `dev.readonly!; dev.touch` raises ReadOnlyRecord: `Readonly` has no `touch`.

use loco_orm::prelude::*;

#[model(table_name = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: String,
}

#[model(table_name = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub credit_limit: Option<i32>,
}

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

async fn write(db: &Db) {
    let dev = Developer::find(Id::new(1)).on(db).await.unwrap().readonly();
    let _ = dev.touch().on(db).await;
}

fn main() {}
