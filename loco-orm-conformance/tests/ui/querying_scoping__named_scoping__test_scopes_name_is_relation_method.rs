// named_scoping_test.rb:185 `scope :to_sql, -> { .. }` (and `records`, `to_ary`, `explain`) raises `ArgumentError` ("You tried to
// define a scope named \"to_sql\" on the model .., but ActiveRecord::Relation already defined an instance method with the same name").
// A scope here is a method of a trait on `Query<Post>`: `to_sql` is a method of `Query` itself, so the trait's one cannot be called
// as `query.to_sql(..)` with the scope's arguments (D3116).
use loco_orm::prelude::*;

#[model(table = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

trait Scopes {
    fn to_sql(self, extra: bool) -> Query<Post>;
}

impl Scopes for Query<Post> {
    fn to_sql(self, _extra: bool) -> Query<Post> {
        self
    }
}

fn probe() {
    let _ = Post::query().to_sql(true);
}

fn main() {}
