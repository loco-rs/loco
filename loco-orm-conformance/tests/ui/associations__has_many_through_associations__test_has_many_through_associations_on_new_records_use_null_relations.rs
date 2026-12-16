// has_many_through_associations_test.rb:1372 `Person.new.posts` answers an empty relation without a query. A `NewPerson` builder has no `posts`: an association is read from a stored record
// that was loaded with it.

use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub person_id: Option<i64>,
}

#[model(table_name = "people")]
#[has_many(posts: Post, foreign_key = person_id)]
pub struct Person {
    pub id: Id<Person>,
}

fn read() {
    let _ = Person::new().posts();
}

fn main() {}
// probe-expects: E0599
