// readonly_test.rb:69 `dev.update_columns(..)` on a readonly record raises ReadOnlyRecord. The write is
// `dev.change().set(..).update_columns(..)`, and a `Readonly<Developer>` has no `change()`.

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
    let _ = dev.change().set(Developer::name, "New name").update_columns().on(db).await;
}

fn main() {}
// probe-expects: E0599
