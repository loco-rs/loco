// named_scoping_test.rb:185 `scope :explain, -> { .. }` (and `to_sql`, `records`, `to_ary`) raises `ArgumentError` ("You tried to
// define a scope named \"to_sql\" on the model .., but ActiveRecord::Relation already defined an instance method with the same name").
// A scope here is a method of a trait on `Query<Post>`: `explain` is a method of `Query` itself, so the trait's one cannot be called
// as `query.explain(..)` with the scope's arguments (D3116).
use loco_orm::prelude::*;

#[model(table_name = "posts")]
pub struct Post {
    pub id: Id<Post>,
}

trait Scopes {
    fn explain(self, extra: bool) -> Query<Post>;
}

impl Scopes for Query<Post> {
    fn explain(self, _extra: bool) -> Query<Post> {
        self
    }
}

fn probe() {
    let _ = Post::query().explain(true);
}

fn main() {}
// probe-expects: E0308
