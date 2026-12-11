// readonly_test.rb:40 `dev.readonly!; dev.touch` raises ReadOnlyRecord: `Readonly` has no `touch`.

use loco_orm::prelude::*;

#[model(table = "developers")]
pub struct Developer {
    pub id: Id<Developer>,
    pub name: String,
}

#[model(table = "accounts")]
pub struct Account {
    pub id: Id<Account>,
    pub credit_limit: Option<i32>,
}

#[model(table = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: String,
}

async fn write(db: &Db) {
    let dev = Developer::find(Id::new(1), db).await.unwrap().readonly();
    let _ = dev.touch(db).await;
}

fn main() {}
