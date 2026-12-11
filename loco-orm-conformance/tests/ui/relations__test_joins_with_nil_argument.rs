// relations_test.rb:545 `DependentFirm.joins(nil)` is ignored in Rails: `join` takes a relation, `None` is not one.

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

fn joins() {
    let _ = Post::query().join(None);
}

fn main() {}
