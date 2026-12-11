// to_sql_test.rb:366 `test_the to_sql visitor unsupported input should raise UnsupportedVisitError`: Arel raises
// at run time when a visitor meets a class it has no method for (`nil`). A condition's right-hand side is a typed
// value of the column's type, so a value no visitor knows (here `()`) is rejected at compile time (D66.4).

use loco_orm::prelude::*;
use loco_orm_conformance::arel::User;

fn main() {
    let _ = User::filter(User::id.eq(()));
}
