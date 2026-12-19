// readonly_test.rb:58 `dev.update_column(..)` on a readonly record raises ReadOnlyRecord: `Readonly` has no `update_column`.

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
    let _ = dev.update_column(Developer::name, "New name".to_owned(), db).await;
}

fn main() {}
// probe-expects: E0599
