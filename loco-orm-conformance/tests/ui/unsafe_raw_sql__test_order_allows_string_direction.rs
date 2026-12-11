// unsafe_raw_sql_test.rb:42 `order(title: "asc")`: a direction is a value of `Dir`, not text.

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

fn order() {
    let _ = Post::query().order_by((Post::title, "asc"));
}

fn main() {}
