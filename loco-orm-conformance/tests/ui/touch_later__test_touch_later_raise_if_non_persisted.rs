// touch_later_test.rb:15 `Invoice.new.touch_later` raises ActiveRecordError: `touch_later` is a method of a persisted record, not of the `new()` builder.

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

async fn later(db: &Db) {
    let _ = Account::new().touch_later(db).await;
}

fn main() {}
