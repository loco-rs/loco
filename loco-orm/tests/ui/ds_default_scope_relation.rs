use loco_orm::prelude::*;

// A default scope is a function `fn(Query<M>) -> Query<M>`, not a relation value: Rails raises
// `ArgumentError` for `default_scope(Post.where(..))` at run time, here it does not compile.
#[model(table_name = "things", default_scope = Thing::filter(Thing::id.eq(Id::new(1))))]
pub struct Thing {
    pub id: Id<Thing>,
}

fn main() {}
