// reflection_test.rb:177 `reflect_on_association(:account_invalid).klass` raises `ArgumentError` (the class is not an `ActiveRecord::Base`). The target of a relation is a model: a type that
// is not a `#[model]` does not satisfy the bound.

use loco_orm::prelude::*;

#[model(table_name = "users")]
#[has_one(account_invalid: AccountInvalid)]
pub struct User {
    pub id: Id<User>,
}

pub struct AccountInvalid {
    pub id: i64,
}

fn main() {}
