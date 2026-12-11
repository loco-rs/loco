// relation/select_test.rb:11 `Post.select(nil)` is ignored in Rails: `select` takes columns, `None` is not one.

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

fn select() {
    let _ = Post::query().select(None);
}

fn main() {}
