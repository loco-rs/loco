// readonly_test.rb:17 `dev.readonly!` then `dev.save!` raises ReadOnlyRecord: a `Readonly<Developer>` has no `change()`, so there is nothing to save.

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
    let _ = dev.change();
}

fn main() {}
