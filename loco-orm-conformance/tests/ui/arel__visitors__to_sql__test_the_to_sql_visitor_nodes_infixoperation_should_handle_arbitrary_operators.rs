// to_sql_test.rb:627 `InfixOperation.new("&&", a, b)` writes any operator between any two nodes. An operator is a method of the expression's type: there is no way to name one by its text.

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::name.infix("&&", User::name);
}
// probe-expects: E0599
