// finder_test.rb:460 `customers.include?("I'm not an AR object")` on a loaded relation answers false. A loaded relation is a `Vec<Topic>`:
// asking it for a string is a type error.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub title: Option<String>,
    pub body: Option<String>,
    pub author_id: Option<i64>,
}

#[model(table_name = "topics")]
pub struct Topic {
    pub id: Id<Topic>,
    pub title: Option<String>,
}

fn include(customers: Vec<Topic>) -> bool {
    customers.contains(&"I'm not an AR object")
}

fn main() {}
