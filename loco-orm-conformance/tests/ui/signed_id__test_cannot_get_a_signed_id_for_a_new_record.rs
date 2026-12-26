// signed_id_test.rb:280 `Account.new.signed_id` raises ArgumentError: `Account::new()` is a builder, only a loaded or created `Account` has `signed_id`.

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

async fn sign(db: &Db) {
    let _ = Account::new().signed_id(db);
}

fn main() {}
