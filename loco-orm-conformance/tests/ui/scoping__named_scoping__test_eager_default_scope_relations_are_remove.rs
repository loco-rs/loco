// named_scoping_test.rb:586 `test_eager_default_scope_relations_are_remove`: Rails raises
// `ArgumentError` for `default_scope(klass.where(id: ..))`, a relation built before the class has
// its scope. A loco-orm default scope is a `fn(Query<M>) -> Query<M>` the model names; a `Query`
// value in its place is a type error.
use loco_orm::prelude::*;

#[model(table_name = "posts", default_scope = Klass::filter(Klass::id.eq(Id::new(1))))]
pub struct Klass {
    pub id: Id<Klass>,
}

fn main() {}
