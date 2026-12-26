// readonly_test.rb:17 `dev.readonly!` then `dev.save!` and `dev.destroy` raise ReadOnlyRecord: a `Readonly<Developer>` has no `change()`, so
// there is nothing to save, and no `destroy`.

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
    let _ = dev.change();
    let _ = dev.destroy().on(db).await;
}

fn main() {}
