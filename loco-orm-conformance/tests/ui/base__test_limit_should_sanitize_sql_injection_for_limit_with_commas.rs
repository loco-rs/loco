// base_test.rb:205 `Topic.limit("1, 7 procedure help()")` raises ArgumentError: `limit` takes a number, no text reaches the SQL.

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

fn limit() {
    let _ = Post::query().limit("1, 7 procedure help()");
}

fn main() {}
