// named_scoping_test.rb:185 `scope :explain, -> { .. }` (and `to_sql`, `records`, `to_ary`) raises `ArgumentError` ("You tried to
// define a scope named \"to_sql\" on the model .., but ActiveRecord::Relation already defined an instance method with the same name").
// `#[scopes]` refuses a scope named like a method of `Query`. `records` and `to_ary` are no methods of `Query`, so nothing takes
// their place and those names are free (D4941).
use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
    pub approved: bool,
}

#[scopes]
impl Post {
    #[scope]
    pub fn explain(q: Query<Post>) -> Query<Post> {
        q.filter(Post::approved.eq(true))
    }

    #[scope]
    pub fn to_sql(q: Query<Post>) -> Query<Post> {
        q.filter(Post::approved.eq(true))
    }

    #[scope]
    pub fn records(q: Query<Post>) -> Query<Post> {
        q.filter(Post::approved.eq(true))
    }

    #[scope]
    pub fn to_ary(q: Query<Post>) -> Query<Post> {
        q.filter(Post::approved.eq(true))
    }
}

fn main() {}
