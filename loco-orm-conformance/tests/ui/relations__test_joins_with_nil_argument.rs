// relations_test.rb:545 `DependentFirm.joins(nil)` is ignored in Rails: `joins` takes a relation, `None` is not one.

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

fn joins() {
    let _ = Post::query().joins(None);
}

fn main() {}
