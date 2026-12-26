// reflection_test.rb:165 `UserWithInvalidRelation.reflect_on_association(:not_a_class).klass` raises `NameError` ("uninitialized constant NotAClass"). The target of a relation is a
// Rust type: one that does not exist does not resolve.

use loco_orm::prelude::*;

#[model(table_name = "users")]
#[has_one(not_a_class: NotAClass)]
pub struct User {
    pub id: Id<User>,
}

fn main() {}
// probe-expects: E0425
