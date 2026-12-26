// reflection_test.rb:667 `reflect_on_association(:not_a_class)` on a relation whose class does not
// exist still answers `has_inverse?` without raising. The target of a relation is a type: one that
// does not exist is not a relation.

use loco_orm::prelude::*;

#[model(table_name = "users")]
#[has_one(not_a_class: NotAClass)]
pub struct User {
    pub id: Id<User>,
}

fn main() {}
// probe-expects: E0425
